//! The item, set, drop, skill and trigger pages of the game's own GM window (K240 (4), Phase 8 Task 22). They
//! use the way of the browser's editor ([`carry_out`]): one edit is one transaction with a full load of the
//! content over it, a row of the history with a reason ([`WINDOW_REASON`]: the window has no field for one),
//! and every edit can be taken back in the browser.
//!
//! **Who may** (K240 (5)): the instance looked at the authority of the caller's account, World is asked again
//! here with every call, and an edit reads and locks the rank of the account's row in its own transaction.
//! Nothing the client says about itself is looked at.
//!
//! **What the window showed.** "Load" is answered with the row in force, and the answer is remembered by
//! character and page; "Update" is compared with it, so only what the GM changed is changed, and a value that
//! somebody else changed meanwhile refuses the edit. The skill and trigger pages have no "Load": the client
//! shows its own table, which the server keeps equal to the values in force
//! (`ro_content::Content::client_rows`), so the row in force is what was shown.
//!
//! One task, one call after the other: an edit takes as long as loading the content, and nobody clicks faster.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ro_content::overrides::window::rows::{drop_slots, window_row};
use ro_content::overrides::window::{WINDOW_REASON, WindowRow, drop_edits, drop_page};
use ro_content::overrides::{CellChange, EditRequest, EditTable, Editor, Form, RowKey, store};
use ro_game::gm::{GmAction, GmAudit, GmCall, GmClientCall, GmContext, GmForward, WindowCall};
use ro_login::panel::editor::{EditAction, EditReport, EditorFailure};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::Kmonsteritemtable;
use ro_util::{AccountId, CharacterId};
use tokio::sync::mpsc;

use crate::content_editor::{ContentDesk, carry_out, failure};
use crate::gm_panel::{caller, order, tell};
use crate::logging::subsystem;

/// Calls that wait for the one that runs. Guessed: a GM who clicks again and again is refused after so many.
const QUEUE: usize = 16;

/// The most changes a line names; the history in the browser has them all.
const NAMED_CHANGES: usize = 5;

/// Starts the task; returns where the calls go.
pub(crate) fn spawn(gm: GmContext, desk: ContentDesk) -> mpsc::Sender<GmForward> {
    let (tx, mut rx) = mpsc::channel::<GmForward>(QUEUE);
    tokio::spawn(async move {
        let mut window = Window {
            ctx: gm,
            desk,
            shown: BTreeMap::new(),
        };
        while let Some(forward) = rx.recv().await {
            window.handle(forward).await;
        }
    });
    tx
}

/// What a page showed.
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Row(WindowRow),
    Drops(Kmonsteritemtable),
}

struct Window {
    ctx: GmContext,
    desk: ContentDesk,
    /// By GM and page: at most four pages for each character that was ever a GM's in this run.
    shown: BTreeMap<(CharacterId, EditTable), Shown>,
}

impl Window {
    async fn handle(&mut self, forward: GmForward) {
        let GmForward { gm, call } = forward;
        let (rpc, what) = (call.rpc(), call.audit_text());
        let GmCall::Window(call) = call else {
            return;
        };
        let account = match caller(&self.ctx, gm).await {
            Ok(caller) => caller.account,
            Err(why) => {
                tracing::warn!(
                    target: subsystem::ADMIN,
                    gm_character_id = gm.0,
                    rpc,
                    refused = why.kind(),
                    "GM window call refused"
                );
                self.shown.retain(|(character, _), _| *character != gm);
                return;
            }
        };
        let (came_to, line) = match self.serve(gm, account, *call).await {
            Ok(line) => ("done", line),
            Err(EditorFailure::Refused(why)) => ("refused", Some(format!("Not done: {why}"))),
            Err(why @ EditorFailure::OutcomeUnknown) => ("unknown", Some(why.to_string())),
            Err(why @ EditorFailure::Unavailable) => ("unavailable", Some(why.to_string())),
        };
        tracing::info!(
            target: subsystem::ADMIN,
            gm_character_id = gm.0,
            rpc,
            came_to,
            "GM window call"
        );
        self.ctx
            .note(GmAudit::new(Some(account), None, &what, came_to))
            .await;
        if let Some(line) = line {
            tell(&self.ctx, gm, line).await;
        }
    }

    /// Carries `call` out; the line the GM reads, if one.
    async fn serve(
        &mut self,
        gm: CharacterId,
        account: AccountId,
        call: WindowCall,
    ) -> Result<Option<String>, EditorFailure> {
        match call {
            WindowCall::LoadItem(index) => self.load(gm, EditTable::Item, index).await,
            WindowCall::LoadSet { index, is_extra } => {
                self.load(gm, set_table(is_extra), index).await
            }
            WindowCall::LoadDrops(index) => self.load_drops(gm, index).await,
            WindowCall::Save(wanted) => self.save(gm, account, wanted).await.map(Some),
            WindowCall::SaveDrops(wanted) => self.save_drops(gm, account, *wanted).await.map(Some),
        }
    }

    /// The row in force as the window shows it; `None`: there is none.
    async fn row(&self, table: EditTable, index: i32) -> Result<Option<WindowRow>, EditorFailure> {
        let mut tx = store::begin(&self.desk.pool)
            .await
            .map_err(|e| failure(&e))?;
        window_row(&mut tx, table, index)
            .await
            .map_err(|e| failure(&e))?
            .transpose()
            .map_err(|e| EditorFailure::Refused(e.to_string()))
    }

    async fn drops(&self, index: i32) -> Result<Option<Kmonsteritemtable>, EditorFailure> {
        let mut tx = store::begin(&self.desk.pool)
            .await
            .map_err(|e| failure(&e))?;
        let slots = drop_slots(&mut tx, index).await.map_err(|e| failure(&e))?;
        slots
            .map(|slots| {
                drop_page(index, &slots).ok_or_else(|| {
                    EditorFailure::Refused(
                        "the drop table has a slot the game's window cannot show.".to_owned(),
                    )
                })
            })
            .transpose()
    }

    async fn load(
        &mut self,
        gm: CharacterId,
        table: EditTable,
        index: i32,
    ) -> Result<Option<String>, EditorFailure> {
        let row = self.row(table, index).await?;
        let is_founded = row.is_some();
        let answer = match &row {
            Some(WindowRow::Item(item)) => item_page(true, Some(item.as_ref().clone())),
            Some(WindowRow::Set(set)) => set_page(true, Some(set.as_ref().clone()), false),
            Some(WindowRow::SetExtra(set)) => set_page(true, Some(set.as_ref().clone()), true),
            // Not found; no other table is asked for here.
            _ if table == EditTable::Item => item_page(false, None),
            _ => set_page(false, None, table == EditTable::ItemSetExtra),
        };
        self.answer(gm, table, row.map(Shown::Row), answer).await;
        Ok((!is_founded).then(|| format!("There is no row {index}.")))
    }

    async fn load_drops(
        &mut self,
        gm: CharacterId,
        index: i32,
    ) -> Result<Option<String>, EditorFailure> {
        let page = self.drops(index).await?;
        let is_founded = page.is_some();
        let answer =
            GmClientCall::DropPage(Box::new(social::ClientGetItemDropInfoOnServerParams {
                is_founded,
                monster_item_table: page.clone().or_else(ro_protocol::bits::zeroed),
            }));
        let shown = page.map(Shown::Drops);
        self.answer(gm, EditTable::MonsterDropSlot, shown, answer)
            .await;
        Ok((!is_founded).then(|| format!("Monster {index} has no drop table.")))
    }

    /// Remembers what the page shows from now on and sends it.
    async fn answer(
        &mut self,
        gm: CharacterId,
        page: EditTable,
        shown: Option<Shown>,
        call: GmClientCall,
    ) {
        match shown {
            Some(shown) => self.shown.insert((gm, page), shown),
            None => self.shown.remove(&(gm, page)),
        };
        let character = gm;
        order(&self.ctx, gm, GmAction::Tell { character, call }).await;
    }

    fn editor(&self, account: AccountId) -> Editor {
        Editor {
            account,
            at_ms: self.ctx.clock.unix_millis(),
            reason: WINDOW_REASON.to_owned(),
        }
    }

    async fn save(
        &mut self,
        gm: CharacterId,
        account: AccountId,
        wanted: WindowRow,
    ) -> Result<String, EditorFailure> {
        let (table, row) = (wanted.table(), wanted.key());
        let is_loaded = has_load(table);
        let (shown, form) = if is_loaded {
            let shown = match self.shown.get(&(gm, table)) {
                Some(Shown::Row(shown)) => shown.clone(),
                _ => return Err(load_first()),
            };
            (shown, Form::Loaded)
        } else {
            let shown = self
                .row(table, row.first)
                .await?
                .ok_or_else(|| EditorFailure::Refused(format!("there is no row {}.", row.first)))?;
            (shown, Form::Assumed)
        };
        let compared = shown.compare(&wanted).ok_or_else(load_first)?;
        let texts = (!compared.texts.is_empty()).then(|| {
            format!(
                " Names and texts are the client's own and stay: {}.",
                compared.texts.join(", ")
            )
        });
        let texts = texts.unwrap_or_default();
        if compared.columns.is_empty() {
            return Ok(format!("Nothing was changed.{texts}"));
        }
        let request = EditRequest {
            editor: self.editor(account),
            table,
            row,
            form,
            columns: compared.columns,
        };
        let report = self.run(EditAction::Edit(request)).await?;
        if is_loaded {
            // The edit stands, whatever comes now: without the row the GM loads it again.
            match self.row(table, row.first).await {
                Ok(Some(now)) => self.shown.insert((gm, table), Shown::Row(now)),
                _ => self.shown.remove(&(gm, table)),
            };
        }
        Ok(format!("{}{texts}", line(&report)))
    }

    async fn save_drops(
        &mut self,
        gm: CharacterId,
        account: AccountId,
        wanted: Kmonsteritemtable,
    ) -> Result<String, EditorFailure> {
        let page = (gm, EditTable::MonsterDropSlot);
        let Some(Shown::Drops(shown)) = self.shown.get(&page) else {
            return Err(load_first());
        };
        let edits = drop_edits(shown, &wanted)
            .map_err(|refusal| EditorFailure::Refused(format!("{refusal}.")))?;
        if edits.is_empty() {
            return Ok("Nothing was changed.".to_owned());
        }
        let editor = self.editor(account);
        let requests = edits
            .into_iter()
            .map(|(row, columns)| EditRequest {
                editor: editor.clone(),
                table: EditTable::MonsterDropSlot,
                row,
                form: Form::Loaded,
                columns,
            })
            .collect();
        let report = self.run(EditAction::EditRows { editor, requests }).await?;
        self.shown.insert(page, Shown::Drops(wanted));
        Ok(line(&report))
    }

    /// In a task of its own: a panic in a load must not end the window for every GM.
    async fn run(&self, action: EditAction) -> Result<EditReport, EditorFailure> {
        let desk = self.desk.clone();
        tokio::spawn(async move { carry_out(&desk, action, true).await })
            .await
            .unwrap_or_else(|error| {
                tracing::error!(target: subsystem::DB, %error, "an edit of the game's window did not end");
                Err(EditorFailure::OutcomeUnknown)
            })
    }
}

const fn set_table(is_extra: bool) -> EditTable {
    if is_extra {
        EditTable::ItemSetExtra
    } else {
        EditTable::ItemSet
    }
}

/// Whether the page of `table` has a "Load".
const fn has_load(table: EditTable) -> bool {
    matches!(
        table,
        EditTable::Item | EditTable::ItemSet | EditTable::ItemSetExtra
    )
}

fn load_first() -> EditorFailure {
    EditorFailure::Refused("load the row first: the server compares with what it sent.".to_owned())
}

fn item_page(is_founded: bool, item: Option<ro_protocol::structs::Itemtable>) -> GmClientCall {
    GmClientCall::ItemPage(Box::new(social::ClientGetItemDataOnServerParams {
        is_founded,
        // The parameter is a struct and always written: a page without its row carries a zero one.
        new_item_table: item.or_else(ro_protocol::bits::zeroed),
    }))
}

fn set_page(
    is_founded: bool,
    set: Option<ro_protocol::structs::SetItems>,
    is_set_extra: bool,
) -> GmClientCall {
    GmClientCall::SetPage(Box::new(social::ClientGetSetItemDataOnServerParams {
        is_founded,
        new_set_item_table: set.or_else(ro_protocol::bits::zeroed),
        is_set_extra,
    }))
}

/// What was changed, for the GM's chat.
fn line(report: &EditReport) -> String {
    let named: Vec<String> = report
        .changes
        .iter()
        .take(NAMED_CHANGES)
        .map(change)
        .collect();
    let mut line = format!("Saved: {}", named.join(", "));
    let more = report.changes.len().saturating_sub(NAMED_CHANGES);
    if more > 0 {
        let _ = write!(line, " and {more} more");
    }
    line.push('.');
    for note in &report.notes {
        line.push(' ');
        line.push_str(note);
    }
    line
}

fn change(change: &CellChange) -> String {
    let slot = match change.cell.row {
        RowKey {
            second: Some(slot), ..
        } => format!("slot {slot} "),
        _ => String::new(),
    };
    format!(
        "{slot}{} {} -> {}",
        change.cell.column,
        number(change.was),
        number(change.becomes)
    )
}

fn number(value: ro_content::overrides::CellValue) -> String {
    use ro_content::overrides::CellValue;
    match value {
        CellValue::Null => "none".to_owned(),
        CellValue::Integer(n) => n.to_string(),
        CellValue::Real(x) => x.to_string(),
    }
}
