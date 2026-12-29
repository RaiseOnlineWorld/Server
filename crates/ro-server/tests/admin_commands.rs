//! The GM commands of the admin API (Phase 2 Task 29, `ro_server::admin_commands`): they exist only
//! on a loopback admin API, the development-only ones only in development (and refuse at call time
//! in production); the arguments are parsed strictly; `authority` sets an account's authority for
//! its next login. `kick`, `summon` and `players` reach World and the character's instance (played
//! by the test), the GM panel's forwarded calls are carried out by name, and every call writes one
//! `admin:` audit line (R-SEC-3). The instance side of the command path is in
//! `crates/ro-game/tests/gm.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_admin::{CommandHandler, CommandRegistry};
use ro_content::PremiumKind;
use ro_db::IdentityChange;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo,
    NewCharacter, PasswordHash,
};
use ro_game::gm::{
    CharacterChange, DebugCall, GmAction, GmCall, GmCommand, GmContext, GmForward, GmReply,
    GmTarget, Grant, Identity, NoZoneTransfer, PremiumOrder, SpawnOrder, execute_call,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, HandedOver, SessionAccount, WorldConfig,
    WorldDeps, spawn_world,
};
use ro_server::admin_commands::{
    MAX_NOTICE_CHARS, PHASE3_ROUTES, PHASE4_ROUTES, authority_handler, gm_handler, parse_captcha,
    parse_channel, parse_cheat_move, parse_class, parse_debug_call, parse_give_item, parse_gold,
    parse_inspect, parse_inventory, parse_kick, parse_kill, parse_level, parse_notice,
    parse_players, parse_spawn, parse_speed_limit_override, parse_summon, parse_teleport,
    register_gm_commands, set_authority,
};
use ro_server::gm_panel::{Desks, spawn_gm_forward};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, Gold, ItemId, ManualClock, NpcId, ZoneId};
use serde_json::json;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

#[path = "admin_commands/gm_panel.rs"]
mod gm_panel;
#[path = "admin_commands/load_permit.rs"]
mod load_permit;

const DORION: ZoneId = ZoneId(7000);
const LUNASKAR: ZoneId = ZoneId(2000);
const ENDPOINT: EndpointId = EndpointId(1);

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn context(development: bool) -> (GmContext, Arc<MemAccountRepo>) {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(16).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(29)),
            characters,
        },
    );
    (
        GmContext {
            world: spawned.handle,
            transfer: Arc::new(NoZoneTransfer),
            development,
            notices: None,
            clock,
            audit: None,
            events: None,
        },
        accounts,
    )
}

fn noop() -> CommandHandler {
    Arc::new(|_| Box::pin(async { Ok(json!(null)) }))
}

/// Whether `name` is free in `registry` (a second registration of a taken name is refused).
fn free(registry: &mut CommandRegistry, name: &'static str) -> bool {
    registry.register(name, noop()).is_ok()
}

/// R-SEC-2: the GM commands exist only on a loopback admin API, the Phase 3 ones (Task 32:
/// `spawn`, `kill`, `level`, `class`, `give_item`, `gold`, `inspect`, `inventory`) included.
#[tokio::test]
async fn admin_commands_only_on_loopback() {
    let phase3 = [
        "spawn",
        "kill",
        "level",
        "class",
        "give_item",
        "gold",
        "inspect",
        "inventory",
    ];
    assert_eq!(
        PHASE3_ROUTES.map(|(name, _)| name),
        phase3,
        "the Phase 3 routes"
    );
    let phase4 = [
        "premium_give",
        "premium_complete",
        "premium_switch",
        "premium_remove",
    ];
    assert_eq!(
        PHASE4_ROUTES.map(|(name, _)| name),
        phase4,
        "the Phase 4 routes"
    );
    let (gm, accounts) = context(true);
    let mut registry = CommandRegistry::new();
    let public = "0.0.0.0:9130".parse().unwrap();
    assert!(!register_gm_commands(&mut registry, &gm, accounts.clone(), public).unwrap());
    for name in [
        "teleport",
        "notice",
        "kick",
        "authority",
        "summon",
        "cheat_move",
    ]
    .into_iter()
    .chain(phase3)
    .chain(phase4)
    {
        assert!(free(&mut registry, name), "{name} on a public admin API");
    }

    let mut registry = CommandRegistry::new();
    let loopback = "127.0.0.1:9130".parse().unwrap();
    assert!(register_gm_commands(&mut registry, &gm, accounts, loopback).unwrap());
    for name in [
        "teleport",
        "notice",
        "kick",
        "authority",
        "summon",
        "speed_limit_override",
        "cheat_move",
    ]
    .into_iter()
    .chain(phase3)
    .chain(phase4)
    {
        assert!(!free(&mut registry, name), "{name} registered on loopback");
    }
}

/// Phase 8 Task 20: the five kinds, nothing else.
#[test]
fn a_captcha_names_one_of_five_kinds() {
    assert_eq!(
        parse_captcha(&args("7 3")),
        Ok(GmCommand::Captcha {
            character: CharacterId(7),
            kind: ro_protocol::enums::ECaptchaType::UpgradeCount,
        })
    );
    for bad in ["7", "7 0", "7 6", "7 256", "x 3", "7 3 1", ""] {
        assert!(parse_captcha(&args(bad)).is_err(), "{bad}");
    }
}

/// Phase 8 Task 21: a cheat move names a character and one of the three modes, nothing else.
#[test]
fn a_cheat_move_names_fly_ghost_or_walk() {
    for (text, mode) in [
        ("7 fly", ro_game::gm::CheatMove::Fly),
        ("7 ghost", ro_game::gm::CheatMove::Ghost),
        ("7 walk", ro_game::gm::CheatMove::Walk),
    ] {
        assert_eq!(
            parse_cheat_move(&args(text)),
            Ok(GmCommand::CheatMove {
                character: CharacterId(7),
                mode,
            }),
            "{text}"
        );
    }
    for bad in ["7", "7 swim", "7 Fly", "x fly", "7 fly 1", ""] {
        assert!(parse_cheat_move(&args(bad)).is_err(), "{bad}");
    }
}

/// K278: the four calls of the nine that no client of this build takes are the catalog's `never_sent` rows.
/// The server writes none of them: the `debug_call` route refuses each by its number, with or without
/// parameters, with its reason, and builds no command (`docs/tools/debug-calls.md`).
// covers: rpc:ModularPlayerCharacter_C.multiCastSetMovementMode
// covers: rpc:ModularPlayerCharacter_C.DebugDrawCinet
// covers: rpc:ModularPlayerCharacter_C.RootMotionDebugClientPrintOnScreen
// covers: rpc:MMOPlayerController_C.OnServerStartedVisualLogger
#[test]
fn the_debug_call_route_refuses_the_four_calls_this_client_does_not_take() {
    let not_this_build = "not a call of this client build (17.0.0)";
    let engine_debug = "an engine debug call, a no-op in a Shipping client";
    let withheld = [
        ("2", "multiCastSetMovementMode", not_this_build),
        ("3", "DebugDrawCinet", not_this_build),
        ("4", "RootMotionDebugClientPrintOnScreen", engine_debug),
        ("9", "OnServerStartedVisualLogger", engine_debug),
    ];
    for (number, name, why) in withheld {
        let refusal = Err(format!("call {number} ({name}) is not offered: {why}"));
        assert_eq!(
            parse_debug_call(&args(&format!("7 {number} 1"))),
            refusal,
            "{name}"
        );
        assert_eq!(
            parse_debug_call(&args(&format!("7 {number} 1 1 2 3"))),
            refusal,
            "{name} with parameters"
        );
    }
    // Vacuum guard: an offered call of the same shape builds its command.
    assert_eq!(
        parse_debug_call(&args("7 8 1")),
        Ok(GmCommand::DebugCall {
            character: CharacterId(7),
            call: DebugCall::RunOnOwnerClient,
            repeat: 1,
        })
    );
}

/// The Phase 3 routes parse their arguments strictly (Task 32).
#[test]
fn phase3_arguments_are_parsed_strictly() {
    let c = CharacterId(7);
    assert_eq!(
        parse_spawn(&args("7 52021")),
        Ok(GmCommand::SpawnMonster {
            near: c,
            npc: NpcId(52_021),
            count: 1,
            at: None,
            radius_cm: 0.0,
        })
    );
    assert_eq!(
        parse_spawn(&args("7 52021 3 10 -20 30")),
        Ok(GmCommand::SpawnMonster {
            near: c,
            npc: NpcId(52_021),
            count: 3,
            at: Some(Vec3::new(10.0, -20.0, 30.0)),
            radius_cm: 0.0,
        })
    );
    assert_eq!(
        parse_kill(&args("7")),
        Ok(GmCommand::KillPlayer { character: c })
    );
    assert_eq!(
        parse_kill(&args("7 1030")),
        Ok(GmCommand::KillNpc {
            near: c,
            actor_id: 1030
        })
    );
    assert_eq!(
        parse_level(&args("7 60")),
        Ok(GmCommand::SetLevel {
            character: c,
            level: 60
        })
    );
    assert_eq!(
        parse_class(&args("7 110")),
        Ok(GmCommand::SetClass {
            character: c,
            class: ro_content::PlayerClass::Archmage,
        })
    );
    assert_eq!(
        parse_give_item(&args("7 389010000 5")),
        Ok(GmCommand::GiveItem {
            character: c,
            item: ItemId(389_010_000),
            count: 5,
        })
    );
    assert_eq!(
        parse_gold(&args("7 -500")),
        Ok(GmCommand::GiveGold {
            character: c,
            amount: Gold(-500),
        })
    );
    assert_eq!(
        parse_inspect(&args("7 1030")),
        Ok(GmCommand::InspectTarget {
            target: GmTarget::Npc {
                near: c,
                actor_id: 1030
            },
        })
    );
    assert_eq!(
        parse_inventory(&args("7")),
        Ok(GmCommand::UserInventory { character: c })
    );
    for (parse, bad) in [
        (
            parse_spawn as fn(&[String]) -> Result<GmCommand, String>,
            "7",
        ),
        (parse_spawn, "7 x"),
        (parse_spawn, "7 52021 -1"),
        (parse_spawn, "7 52021 1 1 2"),
        (parse_spawn, "7 52021 1 1 2 nan"),
        (parse_kill, ""),
        (parse_kill, "7 x"),
        (parse_level, "7"),
        (parse_level, "7 x"),
        (parse_class, "7 113"),
        (parse_class, "7 255"),
        (parse_give_item, "7"),
        (parse_give_item, "7 1 -2"),
        (parse_gold, "7 1.5"),
        (parse_gold, "x 5"),
        (parse_inspect, "7 1 2"),
        (parse_inventory, ""),
    ] {
        assert!(parse(&args(bad)).is_err(), "{bad}");
    }
}

/// R-SEC-2: a production server has no development-only GM command (the context also refuses them
/// at call time, `crates/ro-game/tests/gm.rs`).
#[tokio::test]
async fn speed_limit_override_refused_in_production() {
    let (gm, accounts) = context(false);
    let mut registry = CommandRegistry::new();
    let loopback = "127.0.0.1:9130".parse().unwrap();
    assert!(register_gm_commands(&mut registry, &gm, accounts, loopback).unwrap());
    assert!(free(&mut registry, "speed_limit_override"));
    assert!(free(&mut registry, "summon"));
    assert!(!free(&mut registry, "teleport"));
}

#[test]
fn arguments_are_parsed_strictly() {
    assert_eq!(
        parse_teleport(&args("7 1.5 -2 3")).unwrap(),
        GmCommand::Teleport {
            character: CharacterId(7),
            zone: None,
            position: Some(Vec3::new(1.5, -2.0, 3.0)),
        }
    );
    assert_eq!(
        parse_teleport(&args("7 0 0 0 2000")).unwrap(),
        GmCommand::Teleport {
            character: CharacterId(7),
            zone: Some(ZoneId(2000)),
            position: Some(Vec3::ZERO),
        }
    );
    for bad in [
        "",
        "7 1 2",
        "x 1 2 3",
        "7 1 2 nan",
        "7 1 2 3e38",
        "7 1 2 3 zone",
    ] {
        assert!(parse_teleport(&args(bad)).is_err(), "teleport {bad}");
    }
    assert_eq!(
        parse_notice(&args("bakim  10 dakika")).unwrap(),
        GmCommand::Notice {
            text: "bakim 10 dakika".to_owned(),
            global: true,
            scope: None,
            top: true,
        }
    );
    assert!(parse_notice(&[]).is_err());
    assert!(parse_notice(&["x".repeat(MAX_NOTICE_CHARS + 1)]).is_err());
    assert!(parse_notice(&["x".repeat(MAX_NOTICE_CHARS)]).is_ok());
    assert_eq!(
        parse_kick(&args("9")).unwrap(),
        GmCommand::Disconnect {
            character: CharacterId(9)
        }
    );
    assert!(parse_kick(&args("9 9")).is_err());
    assert_eq!(
        parse_channel(&args("9 2")).unwrap(),
        GmCommand::Channel {
            character: CharacterId(9),
            channel: ro_game::world::ChannelNo::new(2).unwrap(),
        }
    );
    for bad in ["9", "9 0", "9 x", "9 2 3"] {
        assert!(parse_channel(&args(bad)).is_err(), "{bad}");
    }
    assert_eq!(
        parse_summon(&args("1 2")).unwrap(),
        GmCommand::Summon {
            character: CharacterId(1),
            to: CharacterId(2)
        }
    );
    assert!(parse_summon(&args("1")).is_err());
    assert_eq!(
        parse_speed_limit_override(&args("1 900")).unwrap(),
        GmCommand::SpeedLimitOverride {
            character: CharacterId(1),
            run_cm_s: Some(900)
        }
    );
    assert_eq!(
        parse_speed_limit_override(&args("1 off")).unwrap(),
        GmCommand::SpeedLimitOverride {
            character: CharacterId(1),
            run_cm_s: None
        }
    );
    for bad in ["1 0", "1 -5", "1 fast", "1"] {
        assert!(parse_speed_limit_override(&args(bad)).is_err(), "{bad}");
    }
}

/// Plan T29-1: `authority <login> <value>` sets an `AuthorityTypes` value on the account (case-
/// insensitive login), applied at its next login; an unknown value or account is refused.
#[tokio::test]
async fn authority_sets_the_account_for_its_next_login() {
    let (_, accounts) = context(true);
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    accounts.create("Kappa", &hash).await.unwrap();
    let answer = set_authority(accounts.as_ref(), &args("kappa 0"))
        .await
        .unwrap();
    assert_eq!(answer["authority"], json!(0));
    let row = accounts.find_by_login("Kappa").await.unwrap().unwrap();
    assert_eq!(row.authority, 0);
    for bad in ["kappa 7", "kappa x", "kappa", "nobody 1"] {
        assert!(
            set_authority(accounts.as_ref(), &args(bad)).await.is_err(),
            "{bad}"
        );
    }
    assert_eq!(
        accounts
            .find_by_login("Kappa")
            .await
            .unwrap()
            .unwrap()
            .authority,
        0,
        "unchanged by the refusals"
    );
}

// ------------------------------------------------------------------------------------------------
// The commands through World (review I-3)
// ------------------------------------------------------------------------------------------------

/// A World with in-memory repositories and the open channels of the test, whose instances the test
/// plays: their inputs arrive on the receivers.
struct Fixture {
    gm: GmContext,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    /// The handed-over players (kept: they are in the game while the test runs).
    players: Vec<HandedOver>,
    /// Their login sessions, in the same order.
    keys: Vec<SessionKey>,
    /// The authority of the next account ([`Self::playing_as`]); 1, a player.
    rank: i32,
}

impl Fixture {
    fn new(development: bool) -> Self {
        let clock = Arc::new(ManualClock::new(1_765_000_000_000));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let spawned = spawn_world(
            WorldConfig {
                credential_ttl_ms: 60_000,
                session_ttl_s: 7_200,
                instance_capacity: 10,
                queue_capacity: NonZeroUsize::new(16).unwrap(),
            },
            WorldDeps {
                clock: clock.clone() as Arc<dyn Clock>,
                rng: Box::new(StdRng::seed_from_u64(29)),
                characters: characters.clone(),
            },
        );
        Self {
            gm: GmContext {
                world: spawned.handle,
                transfer: Arc::new(NoZoneTransfer),
                development,
                notices: None,
                clock,
                audit: None,
                events: None,
            },
            accounts,
            characters,
            players: Vec::new(),
            keys: Vec::new(),
            rank: 1,
        }
    }

    /// Opens channel 1 of `zone` with instance `id`; returns the instance's inputs.
    async fn open(&self, zone: ZoneId, id: u32) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(16);
        self.gm
            .world
            .open_channel(
                ChannelOpen::new(
                    ChannelKey::new(zone, ChannelNo::FIRST),
                    "Zone",
                    ENDPOINT,
                    InstanceHandle {
                        id: InstanceId(id),
                        tx,
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        rx
    }

    /// A character `<login>_hero` of a new account `login`, stored in `zone` and handed over to
    /// its channel's instance: in the game.
    async fn playing(&mut self, login: &str, zone: ZoneId) -> CharacterId {
        self.playing_from(login, zone, None).await
    }

    /// [`Self::playing`] in Dorion with the authority `rank`.
    async fn playing_as(&mut self, login: &str, rank: i32) -> CharacterId {
        self.rank = rank;
        let character = self.playing(login, DORION).await;
        self.rank = 1;
        character
    }

    /// [`Self::playing`] with the zone TCP login coming from `peer`.
    async fn playing_from(
        &mut self,
        login: &str,
        zone: ZoneId,
        peer: Option<std::net::IpAddr>,
    ) -> CharacterId {
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let mut account = self.accounts.create(login, &hash).await.unwrap();
        ro_db::AccountAuthority::set_authority(self.accounts.as_ref(), login, self.rank)
            .await
            .unwrap();
        account.authority = self.rank;
        let character = self
            .characters
            .create(&new_character(account.id, login, zone))
            .await
            .unwrap()
            .id;
        let world = &self.gm.world;
        let key = world
            .open_session(SessionAccount::from(&account))
            .await
            .unwrap();
        world.select(account.id, &key, character).await.unwrap();
        let player = world
            .resolve_tcp_login_from(ENDPOINT, key.as_str(), character, peer)
            .await
            .unwrap()
            .hand_over();
        self.players.push(player);
        self.keys.push(key);
        character
    }
}

fn new_character(account: ro_util::AccountId, login: &str, zone: ZoneId) -> NewCharacter {
    NewCharacter {
        account,
        name: format!("{login}_hero"),
        nation: 1,
        race: 12,
        class: 101,
        level: 1,
        experience: 0,
        health: 41,
        mana: 21,
        strength: 100,
        stamina: 60,
        dexterity: 60,
        intelligence: 40,
        charisma: 40,
        stat_points: 0,
        skill_points: [0; 11],
        zone_id: zone.0,
        position: Vec3::new(100.0, -200.0, 300.0),
        rotation_yaw: 90.0,
        appearance: Appearance {
            skin_color_index: 1,
            eye_index: 2,
            hair_index: 3,
            hair_color: -4,
            eye_color: 5,
            lip_edge_color: 6,
            lip_center_color: 7,
            eye_shadow_color: 8,
            eyelash_color: 9,
            head_tattoo_image_index: 255,
            tattoo_color: 10,
            mask_scalar: 11,
            fade_distance: 12,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        start: ro_db::StartGrant::default(),
        guessed_fields: vec![],
    }
}

/// Plays the instance of `rx` for one GM order: answers it with `reply` and returns its action
/// (other inputs, such as World's channel lists, are skipped).
async fn answer(rx: &mut mpsc::Receiver<InstanceInput>, reply: GmReply) -> GmAction {
    loop {
        match rx.recv().await {
            Some(InstanceInput::Gm(order)) => {
                let action = order.action.clone();
                order.reply.send(reply).unwrap();
                return action;
            }
            Some(_) => {}
            None => panic!("the instance's queue closed"),
        }
    }
}

/// The next order of the instance of `rx` whose answer nobody waits for.
async fn told(rx: &mut mpsc::Receiver<InstanceInput>) -> GmAction {
    loop {
        if let InstanceInput::Gm(order) = rx.recv().await.unwrap() {
            return order.action;
        }
    }
}

/// Plays the instance of `rx` for an identity change (K163): its plan is `plan`, then the apply of
/// the committed identity is done; returns both orders.
async fn planned_and_applied(
    rx: &mut mpsc::Receiver<InstanceInput>,
    plan: &IdentityChange,
) -> (GmAction, GmAction) {
    let planned = answer(rx, GmReply::IdentityPlan(Box::new(plan.clone()))).await;
    let applied = answer(rx, GmReply::Done).await;
    (planned, applied)
}

/// Whether no GM order waits in `rx`.
fn no_order(rx: &mut mpsc::Receiver<InstanceInput>) -> bool {
    std::iter::from_fn(|| rx.try_recv().ok()).all(|input| !matches!(input, InstanceInput::Gm(_)))
}

/// The log lines written while a [`Lines::install`] guard lives (the test's runtime runs its tasks
/// on this thread).
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl Lines {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Lines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Runs `handler` with `text` while capturing the log lines.
async fn call(handler: &CommandHandler, text: &str) -> (Result<serde_json::Value, String>, String) {
    let lines = Lines::default();
    let guard = lines.install();
    let outcome = handler(args(text)).await;
    drop(guard);
    (outcome, lines.text())
}

/// The `admin:` audit lines of `command` in `log`.
fn audit_lines<'a>(log: &'a str, command: &str) -> Vec<&'a str> {
    log.lines()
        .filter(|l| l.contains(" admin: ") && l.contains(&format!("command=\"{command}\"")))
        .collect()
}

fn accepted() -> serde_json::Value {
    json!({ "accepted": true, "completed": false })
}

/// `kick <character>` reaches the character's instance through World as a `Disconnect` and
/// answers "accepted, not completed"; a character that is not in the game is refused and nothing
/// reaches an instance. Each call writes one audit line with the command, its arguments and the
/// outcome (R-SEC-3).
#[tokio::test]
async fn kick_reaches_the_characters_instance() {
    let mut f = Fixture::new(false);
    let mut dorion = f.open(DORION, 1).await;
    let ali = f.playing("Ali", DORION).await;
    let kick = gm_handler(&f.gm, "kick", parse_kick);
    let text = ali.0.to_string();
    let ((outcome, log), action) =
        tokio::join!(call(&kick, &text), answer(&mut dorion, GmReply::Done));
    assert_eq!(action, GmAction::Disconnect { character: ali });
    assert_eq!(outcome.unwrap(), accepted());
    let lines = audit_lines(&log, "kick");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(
        lines[0].contains("GM command done") && lines[0].contains(&format!("numbers={}", ali.0)),
        "{log}"
    );

    let (outcome, log) = call(&kick, "999999").await;
    assert_eq!(outcome.unwrap_err(), "character 999999 is not in the game");
    let lines = audit_lines(&log, "kick");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(
        lines[0].contains("GM command refused") && lines[0].contains("numbers=999999"),
        "{log}"
    );
    assert!(no_order(&mut dorion));
}

/// The development `summon <character> <to-character>` asks where the other character stands, then
/// places the character there through its instance; a production server refuses the route at call
/// time (R-SEC-2) with its audit line, and nothing reaches the instance.
#[tokio::test]
async fn summon_places_the_character_where_the_other_stands() {
    let mut f = Fixture::new(true);
    let mut dorion = f.open(DORION, 1).await;
    let ali = f.playing("Ali", DORION).await;
    let kaan = f.playing("Kaan", DORION).await;
    let at = Vec3::new(1500.0, -300.0, 20.0);
    let summon = gm_handler(&f.gm, "summon", parse_summon);
    let instance = async {
        let located = answer(
            &mut dorion,
            GmReply::Located {
                zone: DORION,
                position: at,
            },
        )
        .await;
        let placed = answer(&mut dorion, GmReply::Done).await;
        (located, placed)
    };
    let text = format!("{} {}", ali.0, kaan.0);
    let ((outcome, log), (located, placed)) = tokio::join!(call(&summon, &text), instance);
    assert_eq!(located, GmAction::Locate { character: kaan });
    assert_eq!(
        placed,
        GmAction::Place {
            character: ali,
            position: at
        }
    );
    assert_eq!(outcome.unwrap(), accepted());
    assert_eq!(audit_lines(&log, "summon").len(), 1, "{log}");

    let production = GmContext {
        development: false,
        ..f.gm.clone()
    };
    let refused = gm_handler(&production, "summon", parse_summon);
    let (outcome, log) = call(&refused, &text).await;
    assert_eq!(
        outcome.unwrap_err(),
        "development command refused in production"
    );
    assert_eq!(audit_lines(&log, "summon").len(), 1, "{log}");
    assert!(no_order(&mut dorion));
}

/// `players` (`GET /cmd/players`) lists the characters in the game from World, on a production
/// server too.
#[tokio::test]
async fn players_lists_the_characters_in_the_game() {
    let mut f = Fixture::new(false);
    let _dorion = f.open(DORION, 1).await;
    let players = gm_handler(&f.gm, "players", parse_players);
    let (outcome, _) = call(&players, "").await;
    assert_eq!(outcome.unwrap(), json!([]), "vacuum guard: nobody yet");
    let ali = f.playing("Ali", DORION).await;
    let (outcome, log) = call(&players, "").await;
    let list = outcome.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["character_id"], json!(ali.0));
    assert_eq!(list[0]["name"], json!("Ali_hero"));
    assert_eq!(list[0]["zone"], json!(DORION.0));
    assert_eq!(list[0]["instance_id"], json!(1));
    assert_eq!(audit_lines(&log, "players").len(), 1, "{log}");
    assert!(parse_players(&args("x")).is_err());
}

/// The GM panel's other-instance calls go to `spawn_gm_forward`'s task (on a production server
/// too): it carries them out by name through World and writes one audit line with the call's
/// arguments; an unknown name is refused with its line. A position update reads its position in
/// the GM's zone (review M-2): a target in another zone goes to the zone transfer, refused until
/// Task 27, and no instance gets an order.
#[tokio::test]
async fn forwarded_gm_panel_calls_are_carried_out_and_audited() {
    let mut f = Fixture::new(false);
    let mut dorion = f.open(DORION, 1).await;
    let mut lunaskar = f.open(LUNASKAR, 2).await;
    let gm = f.playing_as("Ali", 0).await;
    let kaan = f.playing("Kaan", DORION).await;
    let _away = f.playing("Uzak", LUNASKAR).await;
    let logs = Lines::default();
    let guard = logs.install();
    let tx = spawn_gm_forward(f.gm.clone(), f.accounts.clone(), Desks::default());
    let kick = GmCall::Disconnect {
        name: "Kaan_hero".to_owned(),
    };
    tx.send(GmForward { gm, call: kick }).await.unwrap();
    let action = answer(&mut dorion, GmReply::Done).await;
    assert_eq!(action, GmAction::Disconnect { character: kaan });
    for name in ["Yok_hero", "Uzak_hero"] {
        let call = GmCall::UpdatePosition {
            name: name.to_owned(),
            position: Vec3::new(1.0, 2.0, 3.0),
        };
        tx.send(GmForward { gm, call }).await.unwrap();
        // The GM is told why (Phase 8 Task 21).
        let GmAction::Line { character, text } = told(&mut dorion).await else {
            panic!("expected a line for the GM");
        };
        assert_eq!(character, gm);
        assert!(text.starts_with("Not done: "), "{text}");
    }
    let mut text = String::new();
    for _ in 0..200 {
        text = logs.text();
        if text.matches("GM panel call").count() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    drop(guard);
    let lines: Vec<_> = text
        .lines()
        .filter(|l| l.contains(" admin: ") && l.contains("GM panel call"))
        .collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(
        lines[0].contains("carried out")
            && lines[0].contains("rpc=\"Server_GmDisconnectPlayer\"")
            && lines[0].contains("outcome=\"accepted\"")
            && lines[0].contains(&format!("gm_character_id={}", gm.0)),
        "{text}"
    );
    assert!(
        lines[1].contains("refused") && lines[1].contains("refused=\"unknown_name\""),
        "{text}"
    );
    assert!(
        lines[2].contains("refused") && lines[2].contains("refused=\"cross_zone\""),
        "{text}"
    );
    // Review m-1 (K125, R-SEC-1): no audit line names a player.
    for name in ["Kaan_hero", "Yok_hero", "Uzak_hero"] {
        assert!(
            lines.iter().all(|l| !l.contains(name)),
            "{name} in an audit line: {text}"
        );
    }
    assert!(no_order(&mut dorion));
    assert!(no_order(&mut lunaskar));
}

/// Chat E2E round 3: the real chat directory over World (the glue no other test runs, Task 18
/// N-4). A chat socket's candidates are the players admitted from its address, and a Say line's
/// range is the answer of the sender's instance to `ObserversOf`.
#[tokio::test]
async fn the_chat_directory_finds_admissions_by_address_and_asks_the_instance_for_the_range() {
    use ro_social::ChatDirectory as _;
    let mut f = Fixture::new(false);
    let mut dorion = f.open(DORION, 1).await;
    let first: std::net::IpAddr = "10.0.0.1".parse().unwrap();
    let second: std::net::IpAddr = "10.0.0.2".parse().unwrap();
    let ali = f.playing_from("Ali", DORION, Some(first)).await;
    let kaan = f.playing_from("Kaan", DORION, Some(second)).await;
    let directory = ro_server::chat_directory::PeerChatDirectory::new(f.gm.world.clone(), None);
    let handshake =
        ro_social::ChatHandshake::new(std::net::SocketAddr::new(first, 5000), None, None, None);
    let found = directory.candidates(&handshake).await.unwrap();
    assert_eq!(
        found
            .iter()
            .map(|i| (i.character, i.zone_number))
            .collect::<Vec<_>>(),
        [(ali.0, DORION.0)]
    );
    assert_eq!(
        directory.character_identity(kaan.0).await.map(|i| i.name),
        Some("Kaan_hero".to_owned())
    );

    let ask = tokio::spawn(directory.in_range(ali.0));
    loop {
        match tokio::time::timeout(Duration::from_secs(5), dorion.recv())
            .await
            .expect("the instance got no ObserversOf")
        {
            Some(InstanceInput::ObserversOf(question)) => {
                assert_eq!(question.character, ali);
                question.reply.send(Some(vec![kaan])).unwrap();
                break;
            }
            Some(_) => {}
            None => panic!("the instance's queue closed"),
        }
    }
    assert_eq!(ask.await.unwrap(), Some(vec![kaan.0]));
}

/// Phase 4 Task 14: the premium routes build the orders of the character's instance, refuse
/// arguments that are none, and their audit line carries the numbers (ids, kinds, hours).
#[tokio::test]
async fn the_premium_routes_order_the_characters_instance() {
    let mut f = Fixture::new(false);
    let mut dorion = f.open(DORION, 1).await;
    let ali = f.playing("Ali", DORION).await;
    let id = ali.0;
    let cases = [
        (
            "premium_give",
            format!("{id} 4 720"),
            PremiumOrder::Give {
                kind: PremiumKind(4),
                hours: 720,
            },
        ),
        (
            "premium_complete",
            format!("{id} 24"),
            PremiumOrder::GiveComplete { hours: 24 },
        ),
        (
            "premium_switch",
            format!("{id} 5"),
            PremiumOrder::Switch {
                kind: PremiumKind(5),
            },
        ),
        (
            "premium_remove",
            format!("{id} 3"),
            PremiumOrder::Remove {
                kind: PremiumKind(3),
            },
        ),
    ];
    // Nothing else is an order: too few or too many arguments, kind 0, a kind no byte holds, 0 hours,
    // no number.
    let bad_arguments: [&[&str]; 4] = [
        &[
            "1", "1 4", "1 0 1", "1 256 1", "x 3 1", "1 farm 1", "1 3 x", "1 3 -1", "1 2 3 4",
        ],
        &["1", "x 24", "1 day", "1 -1", "1 4294967296", "1 2 3"],
        &["1", "1 0", "1 256", "1 -1", "x 5", "1 battle", "1 2 3"],
        &["1", "1 0", "1 256", "1 -1", "x 3", "1 farm", "1 2 3"],
    ];
    let mut routes = 0;
    for (((route, text, order), (name, parse)), bad) in
        cases.into_iter().zip(PHASE4_ROUTES).zip(bad_arguments)
    {
        assert_eq!(route, name);
        let handler = gm_handler(&f.gm, name, parse);
        let ((outcome, log), got) =
            tokio::join!(call(&handler, &text), answer(&mut dorion, GmReply::Done));
        assert_eq!(outcome.unwrap(), accepted(), "{route}");
        assert_eq!(
            got,
            GmAction::Change {
                character: ali,
                change: CharacterChange::Premium(order),
            }
        );
        let lines = audit_lines(&log, name);
        assert_eq!(lines.len(), 1, "{log}");
        assert!(lines[0].contains(&text), "{log}");
        for bad in bad {
            let args: Vec<String> = bad.split_whitespace().map(str::to_owned).collect();
            assert!(parse(&args).is_err(), "{route} {bad}");
        }
        assert!(parse(&[]).is_err(), "{route}");
        routes += 1;
    }
    assert_eq!(routes, 4, "vacuum guard");
}

/// Task 32: the admin API and the GM panel share one command path. The admin routes `level`,
/// `class`, `give_item`, `gold`, `kill` and `spawn` and the GM panel's forwarded calls of the same
/// command reach the target's instance as the same order; a grant of a character that is not in
/// the game is refused ("log in first") and no instance gets an order.
#[tokio::test]
async fn admin_and_gm_share_one_path() {
    let mut f = Fixture::new(false);
    let mut dorion = f.open(DORION, 1).await;
    let gm = f.playing("Ali", DORION).await;
    let kaan = f.playing("Kaan", DORION).await;
    let kaan_id = kaan.0.to_string();
    let change = |change| GmAction::Change {
        character: kaan,
        change,
    };
    let cases: Vec<(&str, String, GmCall, GmAction)> = vec![
        (
            "level",
            format!("{kaan_id} 60"),
            GmCall::ChangeLevel {
                name: "Kaan_hero".to_owned(),
                level: 60,
            },
            change(CharacterChange::Level(60)),
        ),
        (
            "kill",
            kaan_id.clone(),
            GmCall::KillPlayer {
                name: "Kaan_hero".to_owned(),
            },
            change(CharacterChange::Kill),
        ),
        (
            "give_item",
            format!("{kaan_id} 389010000 5"),
            GmCall::GiveItem {
                name: "Kaan_hero".to_owned(),
                item: 389_010_000,
                count: 5,
                plain: true,
            },
            GmAction::Grant {
                character: kaan,
                grant: Grant::Item {
                    item: ItemId(389_010_000),
                    count: 5,
                },
            },
        ),
    ];
    for (route, text, panel_call, expected) in cases {
        let parse = PHASE3_ROUTES
            .iter()
            .find(|(name, _)| *name == route)
            .map(|(_, parse)| *parse)
            .unwrap();
        let handler = gm_handler(&f.gm, route, parse);
        let ((outcome, _), admin) =
            tokio::join!(call(&handler, &text), answer(&mut dorion, GmReply::Done));
        assert_eq!(outcome.unwrap(), accepted(), "{route}");
        assert_eq!(admin, expected, "{route}: the admin's order");
        let ctx = f.gm.clone();
        let (panel, order) = tokio::join!(
            execute_call(
                &ctx,
                GmForward {
                    gm,
                    call: panel_call,
                }
            ),
            answer(&mut dorion, GmReply::Done)
        );
        assert!(panel.is_ok(), "{route}: {panel:?}");
        assert_eq!(order, admin, "{route}: the panel's order is the admin's");
    }

    // A class change (K163): the instance plans it, World writes it to the database, then the
    // instance applies the committed identity; the admin route and the panel call give the same
    // orders.
    let plan = IdentityChange::Character {
        character: kaan,
        race: 16,
        class: 110,
        points: None,
    };
    let class = gm_handler(&f.gm, "class", parse_class);
    let text = format!("{kaan_id} 110");
    let ((outcome, _), (planned, applied)) =
        tokio::join!(call(&class, &text), planned_and_applied(&mut dorion, &plan));
    assert_eq!(outcome.unwrap(), accepted());
    assert_eq!(
        planned,
        change(CharacterChange::Class(ro_content::PlayerClass::Archmage))
    );
    assert_eq!(
        applied,
        GmAction::ApplyIdentity {
            character: kaan,
            identity: Identity {
                nation: ro_content::Nation::Karus,
                race: ro_content::Race::OrcMageMale,
                class: ro_content::PlayerClass::Archmage,
            },
        }
    );
    let ctx = f.gm.clone();
    let (panel, (panel_planned, panel_applied)) = tokio::join!(
        execute_call(
            &ctx,
            GmForward {
                gm,
                call: GmCall::ChangeClass {
                    name: "Kaan_hero".to_owned(),
                    class: 110,
                },
            }
        ),
        planned_and_applied(&mut dorion, &plan)
    );
    assert!(panel.is_ok(), "{panel:?}");
    assert_eq!(
        (panel_planned, panel_applied),
        (planned, applied),
        "the panel's orders are the admin's"
    );

    // The admin's gold and spawn reach the instance as their orders.
    let gold = gm_handler(&f.gm, "gold", parse_gold);
    let text = format!("{kaan_id} 250");
    let ((outcome, _), order) =
        tokio::join!(call(&gold, &text), answer(&mut dorion, GmReply::Done));
    assert_eq!(outcome.unwrap(), accepted());
    assert_eq!(
        order,
        GmAction::Grant {
            character: kaan,
            grant: Grant::Gold(Gold(250)),
        }
    );
    let spawn = gm_handler(&f.gm, "spawn", parse_spawn);
    let text = format!("{} 52021 2", gm.0);
    let ((outcome, _), order) = tokio::join!(
        call(&spawn, &text),
        answer(&mut dorion, GmReply::Spawned { count: 2 })
    );
    assert_eq!(outcome.unwrap(), json!({ "spawned": 2 }));
    assert_eq!(
        order,
        GmAction::Spawn(SpawnOrder {
            near: gm,
            npc: NpcId(52_021),
            count: 2,
            at: None,
            radius_cm: 0.0,
        })
    );

    // Offline: refused before any instance hears of it.
    let give = gm_handler(&f.gm, "give_item", parse_give_item);
    let (outcome, log) = call(&give, "999999 389010000 1").await;
    let refusal = outcome.unwrap_err();
    assert!(refusal.contains("log in first"), "{refusal}");
    assert_eq!(audit_lines(&log, "give_item").len(), 1, "{log}");
    let (outcome, _) = call(&gold, "999999 5").await;
    assert!(outcome.unwrap_err().contains("log in first"));
    assert!(no_order(&mut dorion));
}

/// Final review B m-5 (K125, R-SEC-1, R-LOG-8): the audit line of a GM command carries ids, kinds
/// and counts only: never an account's login (done or refused: a refusal's text quotes it) nor a
/// notice's text, whose length it carries instead; `authority` names the resolved account id.
#[tokio::test]
async fn audit_lines_carry_no_login_and_no_notice_text() {
    let (gm, accounts) = context(true);
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let id = accounts.create("Kappa", &hash).await.unwrap().id;
    let authority = authority_handler(&gm, accounts.clone());
    let (outcome, log) = call(&authority, "kappa 0").await;
    assert!(outcome.is_ok(), "vacuum guard: the authority was set");
    let lines = audit_lines(&log, "authority");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(!lines[0].to_lowercase().contains("kappa"), "{log}");
    assert!(lines[0].contains(&format!("account_id={}", id.0)), "{log}");
    assert!(lines[0].contains("text_chars=5"), "{log}");
    let (outcome, log) = call(&authority, "nobodyhere 1").await;
    assert!(outcome.unwrap_err().contains("nobodyhere"), "vacuum guard");
    let lines = audit_lines(&log, "authority");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(!lines[0].contains("nobodyhere"), "{log}");

    // Final re-review N-3: a login is text whatever its shape. `valid_login_name` takes 3 to 32
    // of `A-Z a-z 0-9 _ . -`, so a login may be all digits or read as a number (`1e5`, `-2.5`).
    let digits = accounts.create("424242", &hash).await.unwrap().id;
    let (outcome, log) = call(&authority, "424242 0").await;
    assert!(outcome.is_ok(), "vacuum guard: the authority was set");
    let lines = audit_lines(&log, "authority");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(!lines[0].contains("424242"), "{log}");
    assert!(
        lines[0].contains(&format!("account_id={}", digits.0)),
        "{log}"
    );
    assert!(
        lines[0].contains("numbers=0 "),
        "the value is a number: {log}"
    );
    assert!(lines[0].contains("text_chars=6"), "{log}");
    for login in ["1e5", "-2.5"] {
        let (outcome, log) = call(&authority, &format!("{login} 1")).await;
        assert!(outcome.unwrap_err().contains(login), "vacuum guard");
        let lines = audit_lines(&log, "authority");
        assert_eq!(lines.len(), 1, "{log}");
        assert!(!lines[0].contains(login), "{log}");
        assert!(
            lines[0].contains(&format!("text_chars={}", login.len())),
            "{log}"
        );
    }

    // A notice is text, its numbers included.
    let notice = gm_handler(&gm, "notice", parse_notice);
    let (_, log) = call(&notice, "bakim 10 dakika").await;
    let lines = audit_lines(&log, "notice");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(
        !lines[0].contains("bakim") && !lines[0].contains("dakika"),
        "{log}"
    );
    assert!(lines[0].contains("text_chars=13"), "{log}");
    let (_, log) = call(&notice, "987654 31337").await;
    let lines = audit_lines(&log, "notice");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(
        !lines[0].contains("987654") && !lines[0].contains("31337"),
        "{log}"
    );
    assert!(lines[0].contains("text_chars=11"), "{log}");
}

/// K177 (residue review): an argument beyond the most a route's parser takes is never read as a
/// number, so a surplus argument shaped like a number (a login or a note typed by mistake) is
/// logged by its length only; the arguments within the route's usage keep their numbers.
#[tokio::test]
async fn surplus_numeric_arguments_are_logged_by_length_only() {
    let (gm, accounts) = context(true);
    let cases: [(&str, ro_admin::CommandHandler, &str, &str, usize); 3] = [
        (
            "kick",
            gm_handler(&gm, "kick", parse_kick),
            "5 424242",
            "numbers=5 ",
            6,
        ),
        (
            "teleport",
            gm_handler(&gm, "teleport", parse_teleport),
            "1 2 3 4 5 777777",
            "numbers=1 2 3 4 5 ",
            6,
        ),
        (
            "authority",
            authority_handler(&gm, accounts.clone()),
            "kappa 0 31337",
            "numbers=0 ",
            10,
        ),
    ];
    for (route, handler, text, numbers, chars) in cases {
        let surplus = text.rsplit(' ').next().unwrap();
        let (outcome, log) = call(&handler, text).await;
        assert!(
            outcome.unwrap_err().starts_with("usage:"),
            "vacuum guard: {route} refuses the surplus argument"
        );
        let lines = audit_lines(&log, route);
        assert_eq!(lines.len(), 1, "{log}");
        assert!(!lines[0].contains(surplus), "{route}: {log}");
        assert!(lines[0].contains(numbers), "{route}: {log}");
        assert!(
            lines[0].contains(&format!("text_chars={chars}")),
            "{route}: {log}"
        );
    }
}

/// Phase 4 Task 28 (review M-6): the audit line of `cash_give` carries the character and the amount.
/// The pool reaches no database, so the command is refused; its line is written all the same.
#[tokio::test]
async fn the_audit_line_of_cash_give_carries_the_character_and_the_amount() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let handler = ro_server::web_shop::cash_give_handler(
        Arc::new(ro_db::PgCashShop::new(pool)),
        Arc::new(ro_util::ManualClock::new(1_800_000_000_000)),
    );
    let (outcome, log) = call(&handler, "77 -50000").await;
    assert!(outcome.is_err(), "vacuum guard: no database");
    let lines = audit_lines(&log, "cash_give");
    assert_eq!(lines.len(), 1, "{log}");
    assert!(lines[0].contains("numbers=77 -50000"), "{log}");
}

/// Area review M-3: the admin API drops a handler after its time limit; the command may have been
/// carried out, so its audit line is written all the same, with its arguments.
#[tokio::test]
async fn a_command_that_is_cut_off_leaves_its_audit_line() {
    // Takes the connection and never answers, so the command waits for the database.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("postgres://nobody@{}/none", silent.local_addr().unwrap());
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy(&url)
        .unwrap();
    let handler = ro_server::web_shop::cash_give_handler(
        Arc::new(ro_db::PgCashShop::new(pool)),
        Arc::new(ro_util::ManualClock::new(1_800_000_000_000)),
    );
    let lines = Lines::default();
    let guard = lines.install();
    let cut = tokio::time::timeout(std::time::Duration::ZERO, handler(args("77 -50000"))).await;
    drop(guard);
    assert!(cut.is_err(), "vacuum guard: the command was cut off");
    let log = lines.text();
    let written = audit_lines(&log, "cash_give");
    assert_eq!(written.len(), 1, "{log}");
    assert!(written[0].contains("numbers=77 -50000"), "{log}");
    assert!(written[0].contains("outcome not known"), "{log}");
}

/// Re-review N-1 (process): between the leave of the old zone and the login to the new one World knows
/// no character of the live session. The shop then says "not now", which keeps the page; only the end
/// of the session rejects it. The shop's bridge asks this test's World.
#[tokio::test]
async fn a_zone_change_is_no_end_of_the_shops_session() {
    use ro_game::world::SaveCommitted;
    use ro_game::world::{TransferKind, TransferRequest};
    use ro_login::webshop::{ShopFailure, ShopGateway as _};

    let mut f = Fixture::new(true);
    let mut dorion = f.open(DORION, 1).await;
    let (tx, _lunaskar) = mpsc::channel(16);
    let id = InstanceId(2);
    let mut open = ChannelOpen::new(
        ChannelKey::new(LUNASKAR, ChannelNo::FIRST),
        "Lunaskar",
        ENDPOINT,
        InstanceHandle { id, tx },
    )
    .unwrap();
    open.address = Some("203.0.113.42:2000".parse().unwrap());
    f.gm.world.open_channel(open).await.unwrap();
    let character = f.playing("Ali", DORION).await;
    let (player, key) = (f.players.remove(0), f.keys.remove(0));
    let world = f.gm.world.clone();

    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let content = ro_content::test_support::ContentBuilder::new(
        ro_util::ClientBuild::new("2026-12-04").unwrap(),
    )
    .build()
    .unwrap();
    let shop = ro_server::web_shop::ShopBridge::new(
        Arc::new(world.clone()),
        Arc::new(ro_db::PgCharacterRepo::new(pool.clone())),
        Arc::new(ro_db::PgCashShop::new(pool)),
        Arc::new(content),
        ro_game::cash_shop::token::ShopKey::new([9; ro_game::cash_shop::token::KEY_BYTES]),
        Arc::new(ManualClock::new(1_765_000_000_000)),
    );
    let account = player.account.0;
    assert!(shop.open(&key, account).await.is_ok(), "in the old zone");

    let admission = player.admission;
    world
        .request_transfer(TransferRequest {
            character,
            admission,
            zone: LUNASKAR,
            channel: None,
            kind: TransferKind::Zone,
        })
        .await
        .unwrap();
    let issued = loop {
        if let Some(InstanceInput::Transfer(answer)) = dorion.recv().await {
            break answer.outcome.unwrap();
        }
    };
    // The final save of the old zone's instance names the destination.
    let row = &player.row;
    f.characters
        .save_snapshot(&ro_db::CharacterSnapshot {
            id: row.id,
            zone_id: LUNASKAR.0,
            channel: None,
            position: row.position.as_vec3(),
            rotation_yaw: row.rotation_yaw,
            level: row.level,
            experience: row.experience,
            writes_level_and_experience: true,
            health: row.health,
            mana: row.mana,
            appearance: row.appearance.clone(),
            game_total_seconds: 1,
            logged_out_at: None,
            shortcuts: None,
            saved_skills: None,
            professions: None,
            progress: None,
            item_durations: Vec::new(),
            item_rune_flags: Vec::new(),
            item_decrements: Vec::new(),
            premiums: None,
            helper: None,
            auto_loot: None,
            hides_equipment_info: None,
            points: None,
            quests: ro_db::QuestSave::default(),
            settled_rewards: Vec::new(),
        })
        .await
        .unwrap();
    player.leave.report(SaveCommitted::Saved);
    while world.playing_character(character).await.unwrap().is_some() {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        shop.open(&key, account).await,
        Err(ShopFailure::NotInGame),
        "between the zones"
    );
    assert_eq!(
        shop.open(&key, account + 1).await,
        Err(ShopFailure::SessionRejected),
        "another account's"
    );
    let _player = world
        .resolve_teleport_login_from(
            ENDPOINT,
            key.as_str(),
            issued.hash.as_str(),
            character,
            None,
        )
        .await
        .unwrap()
        .hand_over();
    assert!(shop.open(&key, account).await.is_ok(), "in the new zone");
    world.logout(&key).await.unwrap();
    assert_eq!(
        shop.open(&key, account).await,
        Err(ShopFailure::SessionRejected),
        "after the logout"
    );
}
