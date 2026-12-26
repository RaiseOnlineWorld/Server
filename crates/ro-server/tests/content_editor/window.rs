//! The pages of the game's own GM window over the database (K240 (4), `ro_server::gm_window` behind
//! `spawn_gm_forward`): "Load" shows the row in force, "Update" writes what differs with the window's reason,
//! nobody but a full GM reads or writes anything, and the browser takes an edit back.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter,
};
use ro_game::gm::{
    GmAction, GmAudit, GmCall, GmClientCall, GmContext, GmForward, NoZoneTransfer, WindowCall,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, HandedOver, SessionAccount, WorldConfig,
    WorldDeps, spawn_world,
};
use ro_protocol::structs::{Itemtable, Kmonsteritemtable};
use ro_server::gm_panel::{Desks, spawn_gm_forward};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use tokio::sync::mpsc;

use super::*;
use ro_content::overrides::window::WindowRow;

const MONSTER: i32 = 750;
const ENDPOINT: EndpointId = EndpointId(1);
const DORION: ZoneId = ZoneId(7000);

/// The desk of the editor's tests, and its GM in the game with the rank `rank`.
struct Window {
    desk: Desk,
    calls: mpsc::Sender<GmForward>,
    orders: mpsc::Receiver<InstanceInput>,
    rows: mpsc::Receiver<GmAudit>,
    gm: CharacterId,
    /// Kept: it is in the game while the test runs.
    _player: HandedOver,
}

pub(super) fn hero(account: AccountId) -> NewCharacter {
    NewCharacter {
        account,
        name: "EditorGm_hero".to_owned(),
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
        zone_id: DORION.0,
        position: glam::Vec3::ZERO,
        rotation_yaw: 0.0,
        appearance: Appearance {
            skin_color_index: 1,
            eye_index: 2,
            hair_index: 3,
            hair_color: 4,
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

async fn window(rank: i32) -> Window {
    let desk = desk().await;
    let clock = Arc::new(ManualClock::new(START_MS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = spawn_world(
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
    )
    .handle;
    let (tx, orders) = mpsc::channel(16);
    let open = ChannelOpen::new(
        ChannelKey::new(DORION, ChannelNo::FIRST),
        "Zone",
        ENDPOINT,
        InstanceHandle {
            id: InstanceId(1),
            tx,
        },
    );
    world.open_channel(open.unwrap()).await.unwrap();
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    // The account in the game has the number of the one whose rank the database holds.
    let mut account = accounts.create("InGame", &hash).await.unwrap();
    while account.id.0 < desk.gm.0 {
        let login = format!("InGame{}", account.id.0);
        account = accounts.create(&login, &hash).await.unwrap();
    }
    assert_eq!(account.id, desk.gm);
    account.authority = rank;
    let character = characters.create(&hero(desk.gm)).await.unwrap().id;
    let key = world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let player = world
        .resolve_tcp_login_from(ENDPOINT, key.as_str(), character, None)
        .await
        .unwrap()
        .hand_over();
    let (audit, rows) = mpsc::channel(16);
    let context = GmContext {
        world,
        transfer: Arc::new(NoZoneTransfer),
        development: false,
        notices: None,
        clock,
        audit: Some(audit),
        events: None,
    };
    let calls = spawn_gm_forward(
        context,
        Arc::new(desk.accounts.clone()),
        Desks {
            content: Some(desk.content.clone()),
            jail: None,
            moderation: None,
        },
    );
    Window {
        desk,
        calls,
        orders,
        rows,
        gm: character,
        _player: player,
    }
}

impl Window {
    async fn call(&self, call: WindowCall) {
        let call = GmCall::Window(Box::new(call));
        let forward = GmForward { gm: self.gm, call };
        self.calls.send(forward).await.unwrap();
    }

    /// The next order for the GM's client.
    async fn order(&mut self) -> GmAction {
        let wait = async {
            loop {
                if let InstanceInput::Gm(order) = self.orders.recv().await.unwrap() {
                    return order.action;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(30), wait)
            .await
            .expect("an order in time")
    }

    async fn line(&mut self) -> String {
        match self.order().await {
            GmAction::Line { character, text } if character == self.gm => text,
            other => panic!("expected a line for the GM, got {other:?}"),
        }
    }

    async fn page(&mut self) -> GmClientCall {
        match self.order().await {
            GmAction::Tell { character, call } if character == self.gm => call,
            other => panic!("expected a page for the GM, got {other:?}"),
        }
    }

    /// The knife's page after "Load".
    async fn knife(&mut self) -> Itemtable {
        self.call(WindowCall::LoadItem(KNIFE)).await;
        let GmClientCall::ItemPage(page) = self.page().await else {
            panic!("the item page");
        };
        assert!(page.is_founded);
        page.new_item_table.unwrap()
    }

    async fn save(&mut self, item: Itemtable) -> String {
        self.call(WindowCall::Save(WindowRow::Item(Box::new(item))))
            .await;
        self.line().await
    }

    async fn reason(&self) -> Option<String> {
        sqlx::query_scalar("SELECT reason FROM game.content_edit ORDER BY 1 LIMIT 1")
            .fetch_optional(self.desk.db.pool())
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_full_gm_loads_a_row_changes_it_and_the_browser_takes_it_back() {
    let mut w = window(0).await;
    let shown = w.knife().await;
    assert_eq!(
        (shown.num, shown.damage, shown.buy_price),
        (KNIFE, 8, 1_000_000)
    );
    let mut wanted = shown.clone();
    wanted.damage = 15;
    let line = w.save(wanted.clone()).await;
    assert!(line.starts_with("Saved: damage 8 -> 15."), "{line}");
    assert_eq!((w.desk.damage(), w.desk.stored().await), (15, (1, 1)));
    assert_eq!(w.reason().await.as_deref(), Some("from the game window"));
    let audit = [w.rows.recv().await.unwrap(), w.rows.recv().await.unwrap()];
    assert_eq!(audit[0].actor, Some(w.desk.gm));
    assert_eq!(
        audit.map(|row| row.detail),
        [
            format!("Server_GetItemDataOnServer {KNIFE}: done"),
            format!("Server_SetItemDataOnServer {KNIFE}: done"),
        ]
    );

    // The window still shows the row: the next change needs no new "Load".
    wanted.damage = 16;
    assert!(
        w.save(wanted.clone())
            .await
            .starts_with("Saved: damage 15 -> 16.")
    );
    assert_eq!(w.save(wanted).await, "Nothing was changed.");
    assert_eq!(w.desk.damage(), 16);

    let undo = EditAction::UndoOne {
        id: w.desk.newest().await,
        editor: w.desk.editor(START_MS + 1_000),
    };
    w.desk.bridge.run(undo, true).await.unwrap();
    assert_eq!(w.desk.damage(), 15);
}

/// The three looks at the caller, each for itself: World knows a player or a lower GM; World still holds the
/// old rank and the database no longer does. Whatever the client sends, nothing is read or written.
#[tokio::test]
async fn nobody_else_reads_or_writes() {
    for rank in [1, 250] {
        let mut w = window(rank).await;
        let mut wanted = item_of(&w).await;
        wanted.damage = 99;
        let drops = Kmonsteritemtable {
            s_index: MONSTER,
            i_item: vec![KNIFE; 12],
            s_percent: vec![500; 12],
            ruin_type: vec![0; 12],
        };
        for call in [
            WindowCall::LoadItem(KNIFE),
            WindowCall::LoadDrops(MONSTER),
            WindowCall::Save(WindowRow::Item(Box::new(wanted))),
            WindowCall::SaveDrops(Box::new(drops)),
        ] {
            w.call(call).await;
        }
        // No call is answered with anything, and none leaves a row of a GM.
        let silence = tokio::time::timeout(Duration::from_millis(500), w.order()).await;
        assert!(silence.is_err(), "{rank}: {silence:?}");
        assert!(w.rows.try_recv().is_err(), "{rank}");
        assert_eq!((w.desk.damage(), w.desk.stored().await), (8, (0, 0)));
    }

    let mut w = window(0).await;
    let mut wanted = w.knife().await;
    w.desk.accounts.set_authority("EditorGm", 1).await.unwrap();
    wanted.damage = 99;
    assert_eq!(
        w.save(wanted).await,
        "Not done: Only a full GM may do that."
    );
    assert_eq!((w.desk.damage(), w.desk.stored().await), (8, (0, 0)));
}

/// The knife's row without asking the window.
async fn item_of(w: &Window) -> Itemtable {
    let mut conn = w.desk.db.pool().acquire().await.unwrap();
    let row = ro_content::overrides::window::rows::window_row(&mut conn, EditTable::Item, KNIFE)
        .await
        .unwrap();
    let Some(Ok(WindowRow::Item(item))) = row else {
        panic!("{row:?}");
    };
    *item
}

#[tokio::test]
async fn a_save_is_compared_with_what_was_loaded() {
    let mut w = window(0).await;
    let mut wanted = item_of(&w).await;
    wanted.damage = 15;
    // Never loaded in this window.
    let line = w.save(wanted.clone()).await;
    assert!(line.contains("load the row first"), "{line}");

    let _shown = w.knife().await;
    // Another GM is faster, in the browser.
    let faster = w.desk.edit(START_MS, "damage", 8, 10);
    w.desk.bridge.run(faster, true).await.unwrap();
    let line = w.save(wanted.clone()).await;
    assert!(line.contains("was changed meanwhile"), "{line}");
    assert_eq!(w.desk.damage(), 10);

    // What nobody may edit refuses all of it, a text is only left as it is.
    let mut kind = w.knife().await;
    kind.kind = 9;
    kind.damage = 20;
    let line = w.save(kind).await;
    assert_eq!(line, "Not done: kind cannot be edited");
    let mut name = w.knife().await;
    name.str_name = ro_protocol::FString::new("Sword");
    name.damage = 20;
    let line = w.save(name).await;
    assert!(line.starts_with("Saved: damage 10 -> 20."), "{line}");
    assert!(line.ends_with("stay: name."), "{line}");
    assert_eq!(w.desk.damage(), 20);
}

/// A price the shop's list would buy back dearer: the same refusal as in the browser, and nothing is written.
#[tokio::test]
async fn a_rule_of_the_content_refuses_the_edit() {
    let mut w = window(0).await;
    let mut wanted = w.knife().await;
    wanted.sell_price = 0;
    let line = w.save(wanted).await;
    assert!(line.contains("breaks a rule"), "{line}");
    assert_eq!(w.desk.stored().await, (0, 0));
}

#[tokio::test]
async fn an_unknown_row_is_not_found() {
    let mut w = window(0).await;
    w.call(WindowCall::LoadItem(5)).await;
    let GmClientCall::ItemPage(page) = w.page().await else {
        panic!("the item page");
    };
    // The row parameter is a struct the call always writes: a page without its row carries a zero one.
    assert!(!page.is_founded);
    assert_eq!(page.new_item_table, ro_protocol::bits::zeroed());
    assert!(
        page.new_item_table.is_some(),
        "vacuum guard: a zero row exists"
    );
    assert_eq!(w.line().await, "There is no row 5.");
    w.call(WindowCall::LoadSet {
        index: 5,
        is_extra: true,
    })
    .await;
    let GmClientCall::SetPage(page) = w.page().await else {
        panic!("the set page");
    };
    assert!(!page.is_founded && page.is_set_extra);
}

/// A skill page has no "Load": what differs from the row in force is the edit, and the new row is there for
/// the clients.
#[tokio::test]
async fn a_skill_is_changed_without_a_load() {
    const SKILL: i32 = 900_001;
    let mut w = window(0).await;
    let skill = SKILL.to_string();
    let pool = w.desk.db.pool().clone();
    let set = [
        ("magic_id", skill.as_str()),
        ("target_type", "1"),
        ("mana_cost", "20"),
    ];
    insert(&pool, "magic", &set).await;
    let content = load_content(&pool).await.unwrap();
    w.desk.handle.replace(content).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let row = ro_content::overrides::window::rows::window_row(&mut conn, EditTable::Magic, SKILL)
        .await
        .unwrap();
    drop(conn);
    let Some(Ok(WindowRow::Magic(mut wanted))) = row else {
        panic!("{row:?}");
    };
    wanted.msp = 33;
    let wanted = WindowRow::Magic(wanted);
    w.call(WindowCall::Save(wanted.clone())).await;
    let line = w.line().await;
    assert!(line.starts_with("Saved: mana_cost 20 -> 33."), "{line}");
    let content = w.desk.handle.snapshot();
    let told: Vec<&WindowRow> = content.client_rows.iter().map(AsRef::as_ref).collect();
    assert_eq!(told, [&wanted]);
}

/// The measurement of a drop slot as stored: `verified_on`, `measured_kills`, `measured_boxes`, `measured_finds`.
type Measured = (Option<String>, Option<i32>, Option<i32>, Option<i32>);

/// The write of a drop table (`Server_SetItemDropInfoOnServer`, decoded in `ro-game`,
/// `tests/gm_phase3/window.rs`): several slots at once or none, and a changed chance empties the measurement of
/// the old one (K239, K266; P9-290).
#[tokio::test]
async fn the_drop_page_changes_several_slots_at_once_or_none() {
    let mut w = window(0).await;
    let pool = w.desk.db.pool().clone();
    exec(
        &pool,
        &format!(
            "ALTER TABLE content.monster_drop_table DROP CONSTRAINT monster_drop_table_npc_id_fkey; \
             INSERT INTO content.monster_drop_table (npc_id, drop_table_id) VALUES ({MONSTER}, {MONSTER}); \
             INSERT INTO content.monster_drop_slot \
                 (drop_table_id, slot_number, item_id, drop_rate, rune_type, verified_on, \
                  measured_kills, measured_boxes, measured_finds) \
             VALUES ({MONSTER}, 1, {KNIFE}, 300, 0, '2026-12-20', 40, 30, 3), \
                    ({MONSTER}, 2, {KNIFE}, NULL, 0, NULL, NULL, NULL, NULL)"
        ),
    )
    .await;
    w.call(WindowCall::LoadDrops(MONSTER)).await;
    let GmClientCall::DropPage(page) = w.page().await else {
        panic!("the drop page");
    };
    let shown: Kmonsteritemtable = page.monster_item_table.unwrap();
    assert_eq!(shown.s_percent[..3], [300, 0, 0]);
    // A write whose lists the client left out (they decode as empty ones): no slot is the page's.
    let empty = Kmonsteritemtable {
        s_index: MONSTER,
        i_item: Vec::new(),
        s_percent: Vec::new(),
        ruin_type: Vec::new(),
    };
    w.call(WindowCall::SaveDrops(Box::new(empty))).await;
    assert_eq!(
        w.line().await,
        "Not done: the number of slots cannot be edited."
    );
    assert_eq!(w.desk.stored().await, (0, 0));
    let mut wanted = shown.clone();
    // The second one is out of range: the first is not written either.
    wanted.s_percent[0] = 500;
    wanted.s_percent[1] = 10_001;
    w.call(WindowCall::SaveDrops(Box::new(wanted.clone())))
        .await;
    let line = w.line().await;
    assert!(line.contains("outside the column's range"), "{line}");
    assert_eq!(w.desk.stored().await, (0, 0));

    wanted.s_percent[1] = 40;
    w.call(WindowCall::SaveDrops(Box::new(wanted))).await;
    assert_eq!(
        w.line().await,
        "Saved: slot 1 drop_rate 300 -> 500, slot 2 drop_rate none -> 40."
    );
    let rates: Vec<Option<i32>> =
        sqlx::query_scalar("SELECT drop_rate FROM content.monster_drop_slot ORDER BY slot_number")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rates, [Some(500), Some(40)]);
    assert_eq!(w.desk.stored().await, (2, 0), "the row itself was changed");
    let measured: Vec<Measured> = sqlx::query_as(
        "SELECT verified_on::text, measured_kills, measured_boxes, measured_finds \
         FROM content.monster_drop_slot ORDER BY slot_number",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        measured,
        [(None, None, None, None), (None, None, None, None)],
        "a GM's chance is no measurement"
    );
}
