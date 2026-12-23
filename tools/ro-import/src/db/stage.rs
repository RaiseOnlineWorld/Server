//! Loading the source rows of a table into a temporary table of the current transaction.

use std::sync::Arc;

use sqlx::postgres::PgArguments;
use sqlx::query::Query;
use sqlx::{AssertSqlSafe, PgConnection, Postgres};
use tokio::sync::mpsc;

use super::sync::TableSql;
use super::{count, execute};
use crate::error::ImportError;
use crate::extract::{ExtractorRegistry, SharedPasses};
use crate::mapping::Mapping;
use crate::snapshot::Snapshot;
use crate::source::{IdMaps, SourceFacts, read_table_shared};
use crate::value::{Cell, ColumnType};

/// Rows per `INSERT`.
const BATCH_ROWS: usize = 2_000;
/// Text bytes per `INSERT`, so long descriptions do not add up.
const BATCH_TEXT_BYTES: usize = 8 * 1024 * 1024;
/// Batches that wait for the database before the reader pauses.
const WAITING_BATCHES: usize = 2;

/// One column of a batch, as the array that is bound.
#[derive(Debug)]
enum Array {
    SmallInt(Vec<Option<i16>>),
    Integer(Vec<Option<i32>>),
    BigInt(Vec<Option<i64>>),
    Real(Vec<Option<f32>>),
    Double(Vec<Option<f64>>),
    Boolean(Vec<Option<bool>>),
    Text(Vec<Option<String>>),
}

impl Array {
    /// `None` for types an imported table cannot have.
    fn new(ty: ColumnType) -> Option<Self> {
        Some(match ty {
            ColumnType::SmallInt => Self::SmallInt(Vec::new()),
            ColumnType::Integer => Self::Integer(Vec::new()),
            ColumnType::BigInt => Self::BigInt(Vec::new()),
            ColumnType::Real => Self::Real(Vec::new()),
            ColumnType::DoublePrecision => Self::Double(Vec::new()),
            ColumnType::Boolean => Self::Boolean(Vec::new()),
            ColumnType::Text => Self::Text(Vec::new()),
            ColumnType::Date
            | ColumnType::TimestampTz
            | ColumnType::Uuid
            | ColumnType::Bytea
            | ColumnType::Jsonb => {
                return None;
            }
        })
    }

    /// `false` if the cell has another type than the column.
    fn push(&mut self, cell: Cell) -> bool {
        match (self, cell) {
            (Self::SmallInt(v), Cell::Null) => v.push(None),
            (Self::Integer(v), Cell::Null) => v.push(None),
            (Self::BigInt(v), Cell::Null) => v.push(None),
            (Self::Real(v), Cell::Null) => v.push(None),
            (Self::Double(v), Cell::Null) => v.push(None),
            (Self::Boolean(v), Cell::Null) => v.push(None),
            (Self::Text(v), Cell::Null) => v.push(None),
            (Self::SmallInt(v), Cell::SmallInt(x)) => v.push(Some(x)),
            (Self::Integer(v), Cell::Integer(x)) => v.push(Some(x)),
            (Self::BigInt(v), Cell::BigInt(x)) => v.push(Some(x)),
            (Self::Real(v), Cell::Real(x)) => v.push(Some(x)),
            (Self::Double(v), Cell::Double(x)) => v.push(Some(x)),
            (Self::Boolean(v), Cell::Boolean(x)) => v.push(Some(x)),
            (Self::Text(v), Cell::Text(x)) => v.push(Some(x)),
            _ => return false,
        }
        true
    }

    fn bind(self, query: Query<'_, Postgres, PgArguments>) -> Query<'_, Postgres, PgArguments> {
        match self {
            Self::SmallInt(v) => query.bind(v),
            Self::Integer(v) => query.bind(v),
            Self::BigInt(v) => query.bind(v),
            Self::Real(v) => query.bind(v),
            Self::Double(v) => query.bind(v),
            Self::Boolean(v) => query.bind(v),
            Self::Text(v) => query.bind(v),
        }
    }
}

/// Collects rows and sends them in batches.
struct Batcher {
    types: Vec<ColumnType>,
    arrays: Vec<Array>,
    rows: usize,
    text_bytes: usize,
    sender: mpsc::Sender<Vec<Array>>,
}

impl Batcher {
    fn new(mapping: &Mapping, sender: mpsc::Sender<Vec<Array>>) -> Self {
        let types: Vec<ColumnType> = mapping.columns.iter().map(|c| c.ty).collect();
        Self {
            arrays: types.iter().filter_map(|ty| Array::new(*ty)).collect(),
            types,
            rows: 0,
            text_bytes: 0,
            sender,
        }
    }

    fn push(&mut self, row: Vec<Cell>) -> Result<(), ImportError> {
        for (array, cell) in self.arrays.iter_mut().zip(row) {
            if let Cell::Text(text) = &cell {
                self.text_bytes += text.len();
            }
            if !array.push(cell) {
                return Err(ImportError::Internal(
                    "a cell has another type than its column".to_owned(),
                ));
            }
        }
        self.rows += 1;
        if self.rows >= BATCH_ROWS || self.text_bytes >= BATCH_TEXT_BYTES {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), ImportError> {
        if self.rows == 0 {
            return Ok(());
        }
        let empty = self.types.iter().filter_map(|ty| Array::new(*ty)).collect();
        let batch = std::mem::replace(&mut self.arrays, empty);
        self.rows = 0;
        self.text_bytes = 0;
        // The receiver is gone only after its own error, which is the one that is reported.
        self.sender
            .blocking_send(batch)
            .map_err(|_| ImportError::Internal("the writer stopped".to_owned()))
    }
}

/// Creates the temporary table of `sql` and fills it with the source rows of `mapping`. It disappears
/// with the transaction.
pub(crate) async fn load(
    conn: &mut PgConnection,
    sql: &TableSql,
    mapping: &Arc<Mapping>,
    snapshot: &Arc<Snapshot>,
    registry: &Arc<ExtractorRegistry>,
    shared: &Arc<SharedPasses>,
    id_maps: &IdMaps,
) -> Result<SourceFacts, ImportError> {
    execute(conn, sql.create_stage()).await?;
    let insert = sql.fill_stage();
    let (sender, mut receiver) = mpsc::channel(WAITING_BATCHES);
    let reader = tokio::task::spawn_blocking({
        let (mapping, snapshot) = (Arc::clone(mapping), Arc::clone(snapshot));
        let registry = Arc::clone(registry);
        let shared = Arc::clone(shared);
        let id_maps = id_maps.clone();
        move || {
            let mut batcher = Batcher::new(&mapping, sender);
            let facts = read_table_shared(
                &mapping,
                &snapshot,
                &registry,
                &id_maps,
                &shared,
                &mut |row| batcher.push(row),
            )?;
            batcher.flush()?;
            Ok::<_, ImportError>(facts)
        }
    });
    let mut written = Ok(());
    while let Some(batch) = receiver.recv().await {
        // runtime: built from the stage table and the mapped columns (K81)
        let query = sqlx::query(AssertSqlSafe(insert.clone()));
        let query = batch.into_iter().fold(query, |q, array| array.bind(q));
        if let Err(error) = query.execute(&mut *conn).await {
            written = Err(error);
            break;
        }
    }
    drop(receiver);
    let read = reader
        .await
        .map_err(|e| ImportError::Internal(format!("the reader stopped: {e}")))?;
    written?;
    let facts = read?;

    execute(conn, sql.index_stage()).await?;
    execute(conn, sql.analyze_stage()).await?;
    let staged = count(conn, sql.count_stage()).await?;
    if staged != facts.rows {
        return Err(ImportError::Internal(format!(
            "{staged} of {} rows reached the database",
            facts.rows
        )));
    }
    Ok(facts)
}
