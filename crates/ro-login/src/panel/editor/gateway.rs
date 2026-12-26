//! What the editor needs from the database and the running game; the server wiring implements it, the tests
//! use a fake (R-ARCH-5).

use std::future::Future;
use std::pin::Pin;

use ro_content::overrides::store::CurrentRow;
use ro_content::overrides::{
    CellChange, EditId, EditRequest, EditTable, Editor, KeptCell, NewRow, RowChange, RowKey,
    UndoFilter,
};
use ro_db::PasswordHash;
use ro_db::content_edit::ContentEditRow;
use ro_util::AccountId;

/// A boxed future of the gateway.
pub type EditorFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, EditorFailure>> + Send + 'a>>;

/// Lines of one page of the history.
pub const HISTORY_PER_PAGE: u16 = 50;

/// Why something was not done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditorFailure {
    /// Nothing was changed; the text is for the GM.
    #[error("{0}")]
    Refused(String),
    /// The edit may stand or not: the history says it.
    #[error("the outcome is not known: look at the history")]
    OutcomeUnknown,
    /// The database cannot answer.
    #[error("the database gives no answer; nothing was changed")]
    Unavailable,
}

/// An edit or an undo.
#[derive(Debug, Clone, PartialEq)]
pub enum EditAction {
    /// The form of a row.
    Edit(EditRequest),
    /// One form over several rows of a table, all or none: the drop page of the game's own window. Every
    /// request names the same `editor`.
    EditRows {
        /// Who, when, why.
        editor: Editor,
        /// The rows that differ.
        requests: Vec<EditRequest>,
    },
    /// One edit back.
    UndoOne {
        /// Which.
        id: EditId,
        /// Who, when, why.
        editor: Editor,
    },
    /// Every edit since a time back, of everybody or of one GM.
    UndoSince {
        /// Which.
        filter: UndoFilter,
        /// Who, when, why.
        editor: Editor,
    },
    /// A new row of an operator's drop table (P9-289).
    AddRow {
        /// Who, when, why.
        editor: Editor,
        /// The row.
        row: NewRow,
    },
    /// A row of an operator's drop table removed.
    RemoveRow {
        /// Who, when, why.
        editor: Editor,
        /// The table.
        table: EditTable,
        /// The row.
        row: RowKey,
        /// The whole row as the page before the button showed it; `None` on the first look.
        seen: Option<serde_json::Value>,
    },
}

impl EditAction {
    /// Who asks for it.
    pub const fn editor(&self) -> &Editor {
        match self {
            Self::Edit(request) => &request.editor,
            Self::EditRows { editor, .. }
            | Self::UndoOne { editor, .. }
            | Self::UndoSince { editor, .. }
            | Self::AddRow { editor, .. }
            | Self::RemoveRow { editor, .. } => editor,
        }
    }
}

/// What an action does, or did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditReport {
    /// The changes; the whole content is sound with them.
    pub changes: Vec<CellChange>,
    /// The rows added, removed or put back.
    pub rows: Vec<RowChange>,
    /// What an undo leaves as it is.
    pub kept: Vec<KeptCell>,
    /// What the GM has to know about them.
    pub notes: Vec<String>,
}

/// Which lines of the history to show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    /// Those of this GM.
    pub account: Option<AccountId>,
    /// Those of this table.
    pub table: Option<EditTable>,
}

/// The editor's view of the server.
pub trait EditorGateway: Send + Sync + 'static {
    /// The password hash of `account` while it is an active full GM's.
    fn gm_password(&self, account: AccountId) -> EditorFuture<'_, Option<PasswordHash>>;

    /// Notes the login in the account's history.
    fn logged_in(&self, account: AccountId) -> EditorFuture<'_, ()>;

    /// The account of a login name.
    fn account_named(&self, login_name: String) -> EditorFuture<'_, Option<AccountId>>;

    /// A row as it stands; `None` when there is none.
    fn row(&self, table: EditTable, row: RowKey) -> EditorFuture<'_, Option<CurrentRow>>;

    /// Page `page` (from 0) of the history, the newest first, and whether another follows.
    fn history(
        &self,
        filter: HistoryFilter,
        page: u16,
    ) -> EditorFuture<'_, (Vec<ContentEditRow>, bool)>;

    /// Carries `action` out up to the moment before the commit, with a full load of the content over it; with
    /// `commit` it is written and in force afterwards. Runs to its end even when the caller goes away.
    fn run(&self, action: EditAction, commit: bool) -> EditorFuture<'_, EditReport>;
}
