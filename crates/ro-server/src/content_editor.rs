//! The server's side of the content editor (Phase 8 Tasks 22a and 22b): [`EditorBridge`] implements
//! `ro_login::panel::editor::EditorGateway` over the database and the running game.
//!
//! **One edit is one transaction** (`ro_content::overrides::store`): the rank of the GM is looked at and locked,
//! the rows are read, the edit is planned and written, and the whole content is loaded over it
//! ([`load_content_in`]). Only when that load is sound and the running server can take the content
//! ([`ContentHandle::check`]) is it committed, and only after the commit do the instances get it
//! ([`install`]). A preview does all of it but the commit, so what it shows is what will happen.
//!
//! **One at a time**: edits and `reload_content` share [`ContentDesk`]'s lock, so no older content can take the
//! place of a newer one. An edit runs in a task of its own; a browser that goes away does not stop it between
//! the commit and the instances.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::Timestamp;
use ro_content::overrides::store::{self, CurrentRow};
use ro_content::overrides::{
    Affected, Cell, CurrentCell, EditId, EditPlan, EditRefusal, EditRequest, EditTable, KeptCell,
    RowKey, WHOLE_ROW, plan_add, plan_edit, plan_remove, undo_one, undo_row_one, undo_rows_since,
    undo_since,
};
use ro_content::{Content, ContentError, ContentHandle, load_content_in};
use ro_db::content_edit::{self, ContentEditFilter, ContentEditRow};
use ro_db::{DbError, PasswordHash, PgConnection, PgPool};
use ro_game::gm::GmAudit;
use ro_login::panel::PanelOrigin;
use ro_login::panel::editor::{
    EditAction, EditReport, EditorFailure, EditorFuture, EditorGateway, HISTORY_PER_PAGE,
    HistoryFilter,
};
use ro_login::{LoginError, LoginLimits, PanelConfig, PanelListener};
use ro_util::AccountId;
use tokio::sync::{Mutex, mpsc};

use crate::boot::BootError;
use crate::config::Config;
use crate::content_reload::install;
use crate::logging::subsystem;

/// The content of the running server and the lock of whoever changes it.
#[derive(Debug, Clone)]
pub struct ContentDesk {
    pub(crate) pool: PgPool,
    pub(crate) handle: ContentHandle,
    pub(crate) alone: Arc<Mutex<()>>,
}

impl ContentDesk {
    /// The desk of `handle`, whose content is in the database of `pool`.
    pub fn new(pool: PgPool, handle: ContentHandle) -> Self {
        Self {
            pool,
            handle,
            alone: Arc::default(),
        }
    }
}

/// Binds the editor's listener; `None` without the section `[editor]`.
///
/// # Errors
/// [`BootError`]: the address is not this machine's own, or is taken.
pub(crate) async fn bind(
    cfg: &Config,
    limits: &LoginLimits,
) -> Result<Option<(PanelListener, PanelOrigin)>, BootError> {
    let Some(section) = &cfg.editor else {
        return Ok(None);
    };
    let origin = section
        .origin()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let config = PanelConfig {
        bind: section.bind,
        // Never: without a certificate the listener refuses every address but this machine's.
        tls: None,
        limits: limits.for_panel(EDITOR_PLACES),
        // Its own listener on this machine only, reached without a proxy.
        trusted_proxy: None,
    };
    let listener = PanelListener::bind(&config)
        .await
        .map_err(|error| match error {
            LoginError::Bind { addr, source } => BootError::Listen {
                service: "content editor".to_owned(),
                addr,
                source,
            },
            other => BootError::Login(other),
        })?;
    Ok(Some((listener, origin)))
}

/// Connections of the editor: a few GMs with a browser each. Guessed.
pub const EDITOR_PLACES: usize = 64;

/// The database and the running game, as the editor sees them.
#[derive(Debug, Clone)]
pub struct EditorBridge {
    desk: ContentDesk,
    audit: Option<mpsc::Sender<GmAudit>>,
}

impl EditorBridge {
    /// The bridge over `desk`; logins are noted through `audit`.
    pub fn new(desk: ContentDesk, audit: Option<mpsc::Sender<GmAudit>>) -> Self {
        Self { desk, audit }
    }
}

pub(crate) fn unavailable(error: &dyn std::fmt::Display) -> EditorFailure {
    tracing::error!(target: subsystem::DB, %error, "content editor: the database gives no answer");
    EditorFailure::Unavailable
}

fn refused(refusal: &EditRefusal) -> EditorFailure {
    EditorFailure::Refused(refusal.to_string())
}

/// A failed load or write: the database's, or what the content breaks.
pub(crate) fn failure(error: &ContentError) -> EditorFailure {
    if error.is_of_the_database() {
        unavailable(error)
    } else {
        EditorFailure::Refused(format!(
            "The content breaks a rule with this change: {error}"
        ))
    }
}

impl EditorGateway for EditorBridge {
    fn gm_password(&self, account: AccountId) -> EditorFuture<'_, Option<PasswordHash>> {
        Box::pin(async move {
            let mut conn = self
                .desk
                .pool
                .acquire()
                .await
                .map_err(|e| unavailable(&e))?;
            let hash = content_edit::gm_password(&mut conn, account, false)
                .await
                .map_err(|e| unavailable(&e))?;
            hash.map(|hash| PasswordHash::new(&hash))
                .transpose()
                .map_err(|e| unavailable(&e))
        })
    }

    fn logged_in(&self, account: AccountId) -> EditorFuture<'_, ()> {
        Box::pin(async move {
            if let Some(audit) = &self.audit {
                let row = GmAudit::new(Some(account), None, "content editor", "logged in");
                audit
                    .send(row)
                    .await
                    .map_err(|_| EditorFailure::Unavailable)?;
            }
            Ok(())
        })
    }

    fn account_named(&self, login_name: String) -> EditorFuture<'_, Option<AccountId>> {
        Box::pin(async move {
            let mut conn = self
                .desk
                .pool
                .acquire()
                .await
                .map_err(|e| unavailable(&e))?;
            content_edit::account_of(&mut conn, &login_name)
                .await
                .map_err(|e| unavailable(&e))
        })
    }

    fn row(&self, table: EditTable, row: RowKey) -> EditorFuture<'_, Option<CurrentRow>> {
        Box::pin(async move {
            let mut tx = store::begin(&self.desk.pool)
                .await
                .map_err(|e| failure(&e))?;
            store::current_row(&mut tx, table, row)
                .await
                .map_err(|e| failure(&e))
        })
    }

    fn history(
        &self,
        filter: HistoryFilter,
        page: u16,
    ) -> EditorFuture<'_, (Vec<ContentEditRow>, bool)> {
        Box::pin(async move {
            let mut conn = self
                .desk
                .pool
                .acquire()
                .await
                .map_err(|e| unavailable(&e))?;
            let filter = ContentEditFilter {
                since: None,
                account: filter.account,
                table_name: filter.table.map(|table| table.name().to_owned()),
            };
            let per_page = i64::from(HISTORY_PER_PAGE);
            let skip = i64::from(page).saturating_mul(per_page);
            let mut edits =
                content_edit::edits(&mut conn, &filter, per_page.saturating_add(1), skip)
                    .await
                    .map_err(|e| unavailable(&e))?;
            let is_more = edits.len() > usize::from(HISTORY_PER_PAGE);
            edits.truncate(usize::from(HISTORY_PER_PAGE));
            Ok((edits, is_more))
        })
    }

    fn run(&self, action: EditAction, commit: bool) -> EditorFuture<'_, EditReport> {
        let desk = self.desk.clone();
        Box::pin(async move {
            tokio::spawn(async move { carry_out(&desk, action, commit).await })
                .await
                .unwrap_or_else(|error| {
                    tracing::error!(target: subsystem::DB, %error, "a content edit did not end");
                    Err(EditorFailure::OutcomeUnknown)
                })
        })
    }
}

/// The rows an edit is planned against.
#[derive(Default)]
struct Rows(BTreeMap<(EditTable, RowKey), CurrentRow>);

impl Rows {
    async fn read(
        &mut self,
        conn: &mut PgConnection,
        table: EditTable,
        row: RowKey,
    ) -> Result<(), EditorFailure> {
        if let Some(current) = store::current_row(conn, table, row)
            .await
            .map_err(|e| failure(&e))?
        {
            self.0.insert((table, row), current);
        }
        Ok(())
    }

    fn cell(&self, cell: Cell) -> Option<CurrentCell> {
        self.0
            .get(&(cell.table, cell.row))?
            .get(cell.column)
            .copied()
    }
}

/// What `action` changes; `None` when there is nothing to do.
async fn plan(
    conn: &mut PgConnection,
    action: EditAction,
) -> Result<(Option<EditPlan>, Vec<KeptCell>), EditorFailure> {
    let mut rows = Rows::default();
    match action {
        EditAction::Edit(request) => {
            rows.read(conn, request.table, request.row).await?;
            let plan = plan_edit(&request, |cell| rows.cell(cell)).map_err(|e| refused(&e))?;
            Ok((Some(plan), Vec::new()))
        }
        EditAction::EditRows { editor, requests } => {
            let mut changes = Vec::new();
            for request in requests {
                let request = EditRequest {
                    editor: editor.clone(),
                    ..request
                };
                rows.read(conn, request.table, request.row).await?;
                match plan_edit(&request, |cell| rows.cell(cell)) {
                    Ok(plan) => changes.extend(plan.changes),
                    Err(EditRefusal::NothingChanged) => {}
                    Err(refusal) => return Err(refused(&refusal)),
                }
            }
            if changes.is_empty() {
                return Err(refused(&EditRefusal::NothingChanged));
            }
            let plan = EditPlan {
                editor,
                changes,
                rows: Vec::new(),
            };
            Ok((Some(plan), Vec::new()))
        }
        EditAction::AddRow { editor, row } => {
            let current = store::whole_row(conn, row.table, row.row)
                .await
                .map_err(|e| failure(&e))?;
            let plan = plan_add(editor, &row, current.as_ref()).map_err(|e| refused(&e))?;
            if let Some(missing) = store::missing_reference(conn, &row)
                .await
                .map_err(|e| failure(&e))?
            {
                return Err(refused(&missing));
            }
            Ok((Some(plan), Vec::new()))
        }
        EditAction::RemoveRow {
            editor,
            table,
            row,
            seen,
        } => {
            let current = store::whole_row(conn, table, row)
                .await
                .map_err(|e| failure(&e))?;
            let plan = plan_remove(editor, table, row, current.as_ref(), seen.as_ref())
                .map_err(|e| refused(&e))?;
            Ok((Some(plan), Vec::new()))
        }
        EditAction::UndoOne { id, editor } => {
            let no_edit =
                || EditorFailure::Refused("There is no such edit to take back.".to_owned());
            let stored = content_edit::edit(conn, id.0)
                .await
                .map_err(|e| unavailable(&e))?
                .ok_or_else(no_edit)?;
            let lasts = content_edit::last_edits_of_row(conn, &stored.table_name, &stored.row_key)
                .await
                .map_err(|e| unavailable(&e))?;
            // The last edit of any column of the row, a whole row's included.
            let newest_of_row = lasts.iter().map(|last| last.id).max().unwrap_or(stored.id);
            if let Some(edit) = store::stored_row_edit(&stored).map_err(|e| failure(&e))? {
                let current = store::whole_row(conn, edit.table, edit.row)
                    .await
                    .map_err(|e| failure(&e))?;
                let plan = undo_row_one(&edit, EditId(newest_of_row), editor, current.as_ref())
                    .map_err(|e| refused(&e))?;
                return Ok((Some(plan), Vec::new()));
            }
            let edit = store::stored_edit(&stored)
                .map_err(|e| failure(&e))?
                .ok_or_else(no_edit)?;
            // A row removed or put back after this edit: its value belongs to another row now.
            if let Some(row_edit) = lasts
                .iter()
                .find(|last| last.column_name == WHOLE_ROW && last.id > stored.id)
            {
                return Err(refused(&EditRefusal::NotTheLast {
                    column: edit.cell.column,
                    newer: EditId(row_edit.id),
                }));
            }
            let newest = lasts
                .iter()
                .find(|last| last.column_name == stored.column_name)
                .map(store::stored_edit)
                .transpose()
                .map_err(|e| failure(&e))?
                .flatten()
                .ok_or_else(no_edit)?;
            rows.read(conn, edit.cell.table, edit.cell.row).await?;
            let plan = undo_one(&edit, &newest, editor, |cell| rows.cell(cell))
                .map_err(|e| refused(&e))?;
            Ok((Some(plan), Vec::new()))
        }
        EditAction::UndoSince { filter, editor } => {
            let since = Timestamp::from_millisecond(filter.from_ms)
                .map_err(|_| EditorFailure::Refused("The time is out of range.".to_owned()))?;
            let (history, row_history) = store::history_since(conn, since)
                .await
                .map_err(|e| failure(&e))?
                .ok_or_else(|| {
                    EditorFailure::Refused(format!(
                        "More than {} edits since then: choose a later time.",
                        store::MAX_UNDONE
                    ))
                })?;
            // Rows added, removed or put back go back whole, with the edits of their values.
            let mut wholes = BTreeMap::new();
            for edit in &row_history {
                if let std::collections::btree_map::Entry::Vacant(place) =
                    wholes.entry((edit.table, edit.row))
                {
                    let row = store::whole_row(conn, edit.table, edit.row)
                        .await
                        .map_err(|e| failure(&e))?;
                    place.insert(row);
                }
            }
            let rows_undone = undo_rows_since(&row_history, &history, filter, |table, row| {
                wholes.get(&(table, row)).cloned().flatten()
            });
            let history: Vec<_> = history
                .into_iter()
                .filter(|edit| {
                    !rows_undone
                        .handled
                        .contains(&(edit.cell.table, edit.cell.row))
                })
                .collect();
            let touched: BTreeSet<(EditTable, RowKey)> = history
                .iter()
                .filter(|edit| filter.table.is_none_or(|table| table == edit.cell.table))
                .map(|edit| (edit.cell.table, edit.cell.row))
                .collect();
            for (table, row) in touched {
                rows.read(conn, table, row).await?;
            }
            let undo = undo_since(&history, filter, editor.clone(), |cell| rows.cell(cell))
                .map_err(|e| refused(&e))?;
            let mut kept = undo.kept;
            kept.extend(rows_undone.kept);
            let plan = match undo.plan {
                Some(mut plan) => {
                    plan.rows = rows_undone.changes;
                    Some(plan)
                }
                None if rows_undone.changes.is_empty() => None,
                None => Some(EditPlan {
                    editor,
                    changes: Vec::new(),
                    rows: rows_undone.changes,
                }),
            };
            Ok((plan, kept))
        }
    }
}

/// What the running server cannot say by itself.
fn notes(plan: &EditPlan) -> Vec<String> {
    let affected = Affected::of(&plan.changes);
    let mut notes = Vec::new();
    if !affected.shown_unchanged.is_empty() || !affected.sets.is_empty() {
        notes.push(
            "Players go on seeing the item's old values: their client shows its own table. The server \
             counts with the new ones."
                .to_owned(),
        );
    }
    if !affected.skills.is_empty() || !affected.triggers.is_empty() {
        notes.push(
            "The players' clients are sent the skill's new values; a running effect keeps what it began with."
                .to_owned(),
        );
    }
    if !affected.monsters.is_empty() {
        notes.push("A monster that stands keeps its maximum HP until it comes back.".to_owned());
    }
    if !plan.rows.is_empty() {
        notes.push(
            "Players go on seeing the client's own drop lists. The server drops by the new rows."
                .to_owned(),
        );
    }
    notes
}

/// An edit that the load over it set aside now, but not before.
fn newly_set_aside(before: &Content, after: &Content) -> Option<String> {
    let known = &before.edits.set_aside;
    let new: Vec<String> = after
        .edits
        .set_aside
        .iter()
        .filter(|aside| !known.contains(aside))
        .map(ToString::to_string)
        .collect();
    (!new.is_empty()).then(|| new.join("; "))
}

/// Carries `action` out for the browser's editor and for the game's own window (`gm_window.rs`). **The rank is
/// the account's own row, read and locked in the edit's transaction**: whoever calls this may be wrong about it.
pub(crate) async fn carry_out(
    desk: &ContentDesk,
    action: EditAction,
    commit: bool,
) -> Result<EditReport, EditorFailure> {
    let Ok(_alone) = desk.alone.try_lock() else {
        return Err(EditorFailure::Refused(
            "Another edit or a reload is running. Try again in a moment.".to_owned(),
        ));
    };
    let gm = action.editor().account;
    let mut tx = store::begin(&desk.pool).await.map_err(|e| failure(&e))?;
    if content_edit::gm_password(&mut tx, gm, true)
        .await
        .map_err(|e| unavailable(&e))?
        .is_none()
    {
        return Err(EditorFailure::Refused(
            "Only a full GM may do that.".to_owned(),
        ));
    }
    let (plan, kept) = plan(&mut tx, action).await?;
    let Some(plan) = plan else {
        return Ok(EditReport {
            kept,
            ..EditReport::default()
        });
    };
    store::write_plan(&mut tx, &plan)
        .await
        .map_err(|e| failure(&e))?;
    let content = load_content_in(&mut tx).await.map_err(|e| failure(&e))?;
    if let Some(problem) = newly_set_aside(&desk.handle.snapshot(), &content) {
        return Err(EditorFailure::Refused(format!(
            "The content breaks a rule with this change: {problem}"
        )));
    }
    desk.handle
        .check(&content)
        .map_err(|e| EditorFailure::Refused(e.to_string()))?;
    let report = EditReport {
        notes: notes(&plan),
        kept,
        changes: plan.changes.clone(),
        rows: plan.rows.clone(),
    };
    if !commit {
        // Dropped: rolled back.
        return Ok(report);
    }
    store::commit(tx).await.map_err(|error| {
        if matches!(error, DbError::CommitUnknown(_)) {
            tracing::error!(target: subsystem::DB, %error, "a content edit may be written or not; reload_content brings the game to what the database holds");
            return EditorFailure::OutcomeUnknown;
        }
        unavailable(&error)
    })?;
    tracing::warn!(
        target: subsystem::DB,
        account_id = gm.0,
        changes = report.changes.len(),
        rows = report.rows.len(),
        "content edited by a GM"
    );
    // Checked above, and nobody else changes it meanwhile.
    install(&desk.handle, content).map_err(|error| {
        tracing::error!(target: subsystem::DB, %error, "a written content edit is not in force: use reload_content");
        EditorFailure::OutcomeUnknown
    })?;
    Ok(report)
}
