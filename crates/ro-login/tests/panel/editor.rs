//! The content editor (Phase 8 Task 22) through its router: who gets in, what a form must carry, and that
//! nothing is written before it was shown. The edit itself is `ro-server`'s (`tests/content_editor.rs`).

use super::*;
use ro_content::overrides::store::CurrentRow;
use ro_content::overrides::{
    Cell, CellChange, CellValue, CurrentCell, EditId, EditTable, Editor, NewRow, RowChange, RowKey,
    UndoFilter,
};
use ro_db::AccountAuthority;
use ro_db::content_edit::ContentEditRow;
use ro_login::panel::editor::{
    EditAction, EditReport, EditorDeps, EditorFailure, EditorFuture, EditorGateway, EditorState,
    HistoryFilter, router as editor_router,
};

const HERE: &str = "http://localhost:9132";
const HERE_HOST: &str = "localhost:9132";
const KNIFE: i32 = 110_010_041;
/// A text a careless page would run.
const HOSTILE: &str = "\"><script>alert(1)</script>";

struct FakeEditor {
    accounts: Arc<MemAccountRepo>,
    ran: Mutex<Vec<(EditAction, bool)>>,
    answer: Mutex<Result<EditReport, EditorFailure>>,
    asked: Mutex<Vec<HistoryFilter>>,
}

impl EditorGateway for FakeEditor {
    fn gm_password(&self, account: AccountId) -> EditorFuture<'_, Option<PasswordHash>> {
        Box::pin(async move {
            let row = self.accounts.find_by_login("ali").await.unwrap().unwrap();
            assert_eq!(row.id, account);
            Ok((row.authority == 0).then_some(row.password_hash))
        })
    }

    fn logged_in(&self, _: AccountId) -> EditorFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn account_named(&self, login_name: String) -> EditorFuture<'_, Option<AccountId>> {
        Box::pin(async move {
            let row = self.accounts.find_by_login(&login_name).await.unwrap();
            Ok(row.map(|row| row.id))
        })
    }

    fn row(&self, table: EditTable, row: RowKey) -> EditorFuture<'_, Option<CurrentRow>> {
        Box::pin(async move {
            if (table, row) != (EditTable::Item, RowKey::one(KNIFE)) {
                return Ok(None);
            }
            let mut current = CurrentRow::new();
            for (column, value, over) in [("damage", 8, Some(12)), ("weight", 5, None)] {
                current.insert(
                    column,
                    CurrentCell {
                        row_value: CellValue::Integer(value),
                        overridden: over.map(CellValue::Integer),
                        last: None,
                    },
                );
            }
            Ok(Some(current))
        })
    }

    fn history(
        &self,
        filter: HistoryFilter,
        _: u16,
    ) -> EditorFuture<'_, (Vec<ContentEditRow>, bool)> {
        self.asked.lock().unwrap().push(filter);
        Box::pin(async {
            let edit = ContentEditRow {
                id: 7,
                at: now(),
                account: AccountId(1),
                login_name: HOSTILE.to_owned(),
                table_name: HOSTILE.to_owned(),
                row_key: HOSTILE.to_owned(),
                column_name: HOSTILE.to_owned(),
                old_value: Some(HOSTILE.to_owned()),
                new_value: None,
                reverts: None,
                reason: HOSTILE.to_owned(),
            };
            Ok((vec![edit], true))
        })
    }

    fn run(&self, action: EditAction, commit: bool) -> EditorFuture<'_, EditReport> {
        self.ran.lock().unwrap().push((action, commit));
        let answer = self.answer.lock().unwrap().clone();
        Box::pin(async { answer })
    }
}

struct Desk {
    f: Fixture,
    fake: Arc<FakeEditor>,
    state: Arc<EditorState>,
}

fn changed() -> EditReport {
    EditReport {
        changes: vec![CellChange {
            cell: Cell {
                table: EditTable::Item,
                row: RowKey::one(KNIFE),
                column: "damage",
            },
            old: Some(CellValue::Integer(12)),
            new: Some(CellValue::Integer(15)),
            was: CellValue::Integer(12),
            becomes: CellValue::Integer(15),
            reverts: None,
        }],
        ..EditReport::default()
    }
}

/// Ali has the authority `rank`.
async fn desk(rank: i32) -> Desk {
    let f = fixture().await;
    f.accounts.set_authority("ali", rank).await.unwrap();
    let fake = Arc::new(FakeEditor {
        accounts: f.accounts.clone(),
        ran: Mutex::default(),
        answer: Mutex::new(Ok(changed())),
        asked: Mutex::default(),
    });
    let state = Arc::new(EditorState::new(EditorDeps {
        login: f.login.clone(),
        gateway: fake.clone(),
        passwords: PasswordHasher::for_tests(2),
        rng: Box::new(StdRng::seed_from_u64(3)),
        origin: PanelOrigin::parse(HERE).unwrap(),
    }));
    Desk { f, fake, state }
}

impl Desk {
    async fn send(&self, request: Request<Body>) -> Answer {
        let peer: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        let response = editor_router(self.state.clone())
            .layer(Extension(ConnectInfo(peer)))
            .oneshot(request)
            .await
            .unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        Answer {
            status,
            headers,
            body: String::from_utf8(bytes.to_vec()).unwrap(),
        }
    }

    async fn get(&self, cookie: &str, path: &str) -> Answer {
        let request = Request::builder()
            .uri(path)
            .header(header::HOST, HERE_HOST)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        self.send(request).await
    }

    async fn post_from(
        &self,
        origin: &str,
        cookie: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> Answer {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::HOST, HERE_HOST)
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(encoded(fields)))
            .unwrap();
        self.send(request).await
    }

    async fn post(&self, cookie: &str, path: &str, fields: &[(&str, &str)]) -> Answer {
        self.post_from(HERE, cookie, path, fields).await
    }

    async fn login(&self, password: &str) -> Answer {
        self.post(
            "",
            "/editor/login",
            &[("name", "ali"), ("password", password)],
        )
        .await
    }

    /// The cookie and the form token of a new session.
    async fn session(&self) -> (String, String) {
        let answer = self.login(PASSWORD).await;
        assert_eq!(answer.location(), "/editor", "{}", answer.body);
        let cookie = cookie_of(&answer);
        let page = self.get(&cookie, "/editor").await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.body);
        let (_, rest) = page.body.split_once(r#"name="csrf" value=""#).unwrap();
        (cookie, rest.split_once('"').unwrap().0.to_owned())
    }

    fn ran(&self) -> Vec<(EditAction, bool)> {
        std::mem::take(&mut self.fake.ran.lock().unwrap())
    }
}

const EDIT: [(&str, &str); 6] = [
    ("do", "edit"),
    ("table", "item"),
    ("key", "110010041"),
    ("s_damage", "12"),
    ("v_damage", "15"),
    ("reason", "too weak"),
];

fn with<'a>(csrf: &'a str, fields: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut all = vec![("csrf", csrf)];
    all.extend_from_slice(fields);
    all
}

/// The same words for a wrong password and for the right one of somebody who is no full GM.
#[tokio::test]
async fn only_a_full_gm_gets_in() {
    for rank in [1, 250, 11, 12, 255] {
        let d = desk(rank).await;
        let right = d.login(PASSWORD).await;
        let wrong = d.login("not the password").await;
        assert_eq!(right.status, StatusCode::FORBIDDEN, "{rank}");
        assert_eq!((right.status, &right.body), (wrong.status, &wrong.body));
        assert_eq!(right.cookie(), "");
    }
    let d = desk(0).await;
    assert_eq!(
        d.login("not the password").await.status,
        StatusCode::FORBIDDEN
    );
    d.session().await;
}

#[tokio::test]
async fn a_session_ends_with_the_rank_and_with_the_password() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    d.f.accounts.set_authority("ali", 250).await.unwrap();
    let refused = d.post(&cookie, "/editor/commit", &with(&csrf, &EDIT)).await;
    assert_eq!(refused.location(), "/editor/login");
    assert_eq!(d.ran(), []);
    // The rank comes back; the session does not.
    d.f.accounts.set_authority("ali", 0).await.unwrap();
    assert_eq!(d.get(&cookie, "/editor").await.location(), "/editor/login");
    for path in ["/editor", "/editor/row?table=item&key=1", "/editor/history"] {
        assert_eq!(d.get("", path).await.location(), "/editor/login", "{path}");
    }
}

#[tokio::test]
async fn a_form_needs_its_origin_and_its_token() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    let forms = [
        "/editor/preview",
        "/editor/commit",
        "/editor/undo",
        "/editor/undo-since",
        "/editor/logout",
    ];
    for path in forms {
        let foreign = d
            .post_from("http://evil.example", &cookie, path, &with(&csrf, &EDIT))
            .await;
        assert_eq!(foreign.status, StatusCode::FORBIDDEN, "{path}");
        for token in ["", "0", &csrf[1..]] {
            let answer = d.post(&cookie, path, &with(token, &EDIT)).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path} {token:?}");
        }
        // Two tokens, one of them right.
        let mut twice = with(&csrf, &EDIT);
        twice.push(("csrf", "0"));
        let answer = d.post(&cookie, path, &twice).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(d.ran(), []);
    let other_host = Request::builder()
        .uri("/editor")
        .header(header::HOST, "evil.example")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        d.send(other_host).await.status,
        StatusCode::MISDIRECTED_REQUEST
    );
    let good = d
        .post(&cookie, "/editor/preview", &with(&csrf, &EDIT))
        .await;
    assert_eq!(good.status, StatusCode::OK, "vacuum guard");
}

/// The page before the change shows it and carries the same fields; only its button writes.
#[tokio::test]
async fn an_edit_is_shown_before_it_is_written() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    let shown = d
        .post(&cookie, "/editor/preview", &with(&csrf, &EDIT))
        .await;
    let ran = d.ran();
    let [(EditAction::Edit(request), false)] = ran.as_slice() else {
        panic!("{ran:?}");
    };
    assert_eq!(
        (request.table, request.row),
        (EditTable::Item, RowKey::one(KNIFE))
    );
    assert_eq!(request.editor.account, d.f.ali.id);
    assert_eq!(request.editor.reason, "too weak");
    assert_eq!(request.columns.len(), 1);
    assert_eq!(request.columns[0].seen, CellValue::Integer(12));
    assert_eq!(request.columns[0].wanted, CellValue::Integer(15));
    for (name, value) in EDIT {
        let field = format!(r#"name="{name}" value="{value}""#);
        assert!(shown.body.contains(&field), "{field}: {}", shown.body);
    }
    assert!(shown.body.contains(r#"action="/editor/commit""#));

    let written = d.post(&cookie, "/editor/commit", &with(&csrf, &EDIT)).await;
    assert_eq!(written.status, StatusCode::OK);
    assert!(matches!(d.ran().as_slice(), [(EditAction::Edit(_), true)]));

    // A refused one has no button.
    let refusal = EditorFailure::Refused(HOSTILE.to_owned());
    *d.fake.answer.lock().unwrap() = Err(refusal);
    let refused = d
        .post(&cookie, "/editor/preview", &with(&csrf, &EDIT))
        .await;
    assert!(!refused.body.contains(r#"action="/editor/commit""#));
    assert!(!refused.body.contains("<script>"), "{}", refused.body);
}

#[tokio::test]
async fn an_undo_names_its_edit_or_its_time_and_gm() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    let editor = |reason: &str| Editor {
        account: d.f.ali.id,
        at_ms: START_MILLIS,
        reason: reason.to_owned(),
    };
    let one = [("do", "undo"), ("id", "7"), ("reason", "wrong")];
    d.post(&cookie, "/editor/undo", &with(&csrf, &one)).await;
    let since = [
        ("do", "undo_since"),
        ("since", "2026-12-22 18:30"),
        ("gm", "ali"),
        ("table", "magic"),
        ("reason", "wrong evening"),
    ];
    d.post(&cookie, "/editor/undo-since", &with(&csrf, &since))
        .await;
    assert_eq!(
        d.ran(),
        [
            (
                EditAction::UndoOne {
                    id: EditId(7),
                    editor: editor("wrong"),
                },
                false
            ),
            (
                EditAction::UndoSince {
                    filter: UndoFilter {
                        from_ms: "2026-12-22T18:30:00Z"
                            .parse::<Timestamp>()
                            .unwrap()
                            .as_millisecond(),
                        account: Some(d.f.ali.id),
                        table: Some(EditTable::Magic),
                    },
                    editor: editor("wrong evening"),
                },
                false
            ),
        ]
    );
    // A name nobody has must not become "everybody".
    let mut unknown = since;
    unknown[2] = ("gm", "nobody");
    let answer = d
        .post(&cookie, "/editor/undo-since", &with(&csrf, &unknown))
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    let answer = d.get(&cookie, "/editor/history?gm=nobody").await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(d.ran(), []);
}

/// A row of a drop table is added and removed through the same look before the write (P9-289); the button
/// of a removal carries the row its page showed.
#[tokio::test]
async fn a_drop_row_is_added_and_removed_after_a_look() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    let add = [
        ("do", "add"),
        ("table", "monster_drop_slot"),
        ("key", "750"),
        ("key2", "2"),
        ("n_item_id", "110010041"),
        ("n_drop_group_id", ""),
        ("n_drop_rate", "150"),
        ("n_rune_type", "0"),
        ("reason", "a quest item"),
    ];
    d.post(&cookie, "/editor/preview", &with(&csrf, &add)).await;
    let ran = d.ran();
    let [(EditAction::AddRow { editor, row }, false)] = ran.as_slice() else {
        panic!("{ran:?}");
    };
    assert_eq!(editor.reason, "a quest item");
    assert_eq!(
        *row,
        NewRow {
            table: EditTable::MonsterDropSlot,
            row: RowKey::two(750, 2),
            values: vec![
                ("item_id", CellValue::Integer(110_010_041)),
                ("drop_group_id", CellValue::Null),
                ("drop_rate", CellValue::Integer(150)),
                ("rune_type", CellValue::Integer(0)),
            ],
        }
    );
    // Not a table whose rows are added here.
    let mut item = add;
    item[1] = ("table", "item");
    let answer = d
        .post(&cookie, "/editor/preview", &with(&csrf, &item))
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(d.ran(), []);

    let shown = serde_json::json!({"drop_table_id": 750, "slot_number": 2, "drop_rate": 150});
    *d.fake.answer.lock().unwrap() = Ok(EditReport {
        rows: vec![RowChange {
            table: EditTable::MonsterDropSlot,
            row: RowKey::two(750, 2),
            old: Some(shown.clone()),
            new: None,
            reverts: None,
        }],
        ..EditReport::default()
    });
    let remove = [
        ("do", "remove"),
        ("table", "monster_drop_slot"),
        ("key", "750"),
        ("key2", "2"),
        ("reason", "wrong item"),
    ];
    let page = d
        .post(&cookie, "/editor/preview", &with(&csrf, &remove))
        .await;
    assert!(
        page.body.contains(r#"action="/editor/commit""#),
        "{}",
        page.body
    );
    assert!(page.body.contains(r#"name="seen_row""#), "{}", page.body);
    let seen = shown.to_string();
    let mut commit = remove.to_vec();
    commit.push(("seen_row", &seen));
    d.post(&cookie, "/editor/commit", &with(&csrf, &commit))
        .await;
    let removal = |seen, commit| {
        (
            EditAction::RemoveRow {
                editor: Editor {
                    account: d.f.ali.id,
                    at_ms: START_MILLIS,
                    reason: "wrong item".to_owned(),
                },
                table: EditTable::MonsterDropSlot,
                row: RowKey::two(750, 2),
                seen,
            },
            commit,
        )
    };
    assert_eq!(
        d.ran(),
        [removal(None, false), removal(Some(shown.clone()), true)]
    );
}

/// Every page: no script, nothing from outside unescaped, and the panel's headers.
#[tokio::test]
async fn the_pages_run_nothing_and_escape_everything() {
    let d = desk(0).await;
    let (cookie, csrf) = d.session().await;
    let mut hostile = EDIT;
    hostile[5] = ("reason", HOSTILE);
    let pages = [
        d.get(&cookie, "/editor").await,
        d.get(&cookie, "/editor/row?table=item&key=110010041").await,
        d.get(&cookie, "/editor/history").await,
        d.post(&cookie, "/editor/preview", &with(&csrf, &hostile))
            .await,
        d.get("", "/editor/login").await,
        d.get("", "/nowhere").await,
    ];
    for page in &pages {
        assert!(!page.body.contains("<script"), "{}", page.body);
        let policy = page.headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.starts_with("default-src 'none'"), "{policy}");
        assert_eq!(page.headers[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(page.headers[header::CACHE_CONTROL], "no-store");
    }
    assert!(pages[2].body.contains("&lt;script&gt;"), "vacuum guard");
    assert!(pages[3].body.contains("&lt;script&gt;"), "vacuum guard");
    let row = &pages[1].body;
    assert!(row.contains(r#"name="s_damage" value="12""#), "{row}");
    assert!(row.contains("edited; imported: 8"), "{row}");
}

#[path = "editor_tickets.rs"]
mod tickets;

#[path = "editor_kicks.rs"]
mod kicks;

#[path = "editor_two_factor.rs"]
mod two_factor;
