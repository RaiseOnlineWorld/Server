//! A read-only reader of the tables of an SQLite 3 file, enough for the client's game database
//! (docs/tools/ro-gamedb.md section 3): table b-trees (interior and leaf pages, overflow chains), the
//! record format, the column names and defaults from the stored `CREATE TABLE` text, and rowid aliases
//! (`INTEGER PRIMARY KEY`). Indexes are not read. Everything in the file is untrusted (R-PROTO-7): every
//! offset is checked, chains and trees are bounded, and nothing panics.
//!
//! Not supported, and refused when met: text encodings other than UTF-8, BLOB values, `WITHOUT ROWID`
//! tables, defaults that are not a literal (only when a row needs them).

use crate::Error;

/// A value of a column.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
}

/// A column of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    /// `INTEGER PRIMARY KEY`: the record stores NULL, the value is the rowid.
    pub rowid_alias: bool,
    /// REAL affinity (the type name holds REAL, FLOA or DOUB and none of the stronger words): SQLite stores a
    /// real without a fraction as an integer and reads it back as a real, and so does this reader.
    pub real: bool,
    /// What a row that is shorter than the table gets for this column (SQLite: the column's default).
    pub default: ColumnDefault,
}

/// The `DEFAULT` of a column.
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnDefault {
    /// No `DEFAULT`: NULL.
    None,
    Literal(Value),
    /// An expression that is not a literal; refused only if a row needs it.
    Unsupported(String),
}

/// A table: its columns and its rows in rowid order.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
}

const MAGIC: &[u8; 16] = b"SQLite format 3\0";
const HEADER_SIZE: usize = 100;
const UTF8: u32 = 1;
const LEAF_TABLE: u8 = 0x0D;
const INTERIOR_TABLE: u8 = 0x05;
const MAX_DEPTH: usize = 64;
/// The first page of every database holds the schema table.
const SCHEMA_PAGE: u32 = 1;

/// The tables of the file, in the order of the schema table, without SQLite's own (`sqlite_*`).
pub fn read_tables(file: &[u8]) -> Result<Vec<Table>, Error> {
    let db = Db::open(file)?;
    let schema = db.table_rows(SCHEMA_PAGE)?;
    let mut tables = Vec::new();
    for (_, record) in schema {
        let values = decode_record(&record)?;
        let text = |i: usize| match values.get(i) {
            Some(Value::Text(t)) => Some(t.as_str()),
            _ => None,
        };
        if text(0) != Some("table") {
            continue;
        }
        let name = text(1).ok_or_else(|| malformed("schema row without a table name"))?;
        if name.starts_with("sqlite_") {
            continue;
        }
        let sql =
            text(4).ok_or_else(|| malformed(format!("table {name} has no CREATE TABLE text")))?;
        if sql.to_ascii_uppercase().contains("WITHOUT ROWID") {
            return Err(Error::Unsupported(format!(
                "{name} is a WITHOUT ROWID table"
            )));
        }
        let root = match values.get(3) {
            Some(Value::Integer(n)) => {
                u32::try_from(*n).map_err(|_| malformed(format!("{name}: root page {n}")))?
            }
            _ => return Err(malformed(format!("{name}: no root page"))),
        };
        let columns = parse_columns(sql).map_err(|e| malformed(format!("{name}: {e}")))?;
        let mut rows = Vec::new();
        for (rowid, record) in db.table_rows(root)? {
            rows.push(row(name, &columns, rowid, decode_record(&record)?)?);
        }
        tables.push(Table {
            name: name.to_owned(),
            columns,
            rows,
        });
    }
    Ok(tables)
}

fn malformed(what: impl Into<String>) -> Error {
    Error::Malformed(what.into())
}

/// One row with every column of the table: the rowid for an alias, the default for a column the record
/// does not hold (a column added after the row was written).
fn row(
    table: &str,
    columns: &[Column],
    rowid: i64,
    stored: Vec<Value>,
) -> Result<Vec<Value>, Error> {
    if stored.len() > columns.len() {
        return Err(malformed(format!(
            "{table}: a row has {} values for {} columns",
            stored.len(),
            columns.len()
        )));
    }
    let mut out = Vec::with_capacity(columns.len());
    let mut stored = stored.into_iter();
    for column in columns {
        let value = match stored.next() {
            Some(value) => value,
            None => match &column.default {
                ColumnDefault::None => Value::Null,
                ColumnDefault::Literal(v) => v.clone(),
                ColumnDefault::Unsupported(text) => {
                    return Err(Error::Unsupported(format!(
                        "{table}.{}: default {text}",
                        column.name
                    )));
                }
            },
        };
        let value = match value {
            Value::Integer(n) if column.real => Value::Real(n as f64),
            other => other,
        };
        out.push(if column.rowid_alias {
            match value {
                Value::Null => Value::Integer(rowid),
                Value::Integer(n) if n == rowid => value,
                other => {
                    return Err(malformed(format!(
                        "{table}.{}: {other:?} beside rowid {rowid}",
                        column.name
                    )));
                }
            }
        } else {
            value
        });
    }
    Ok(out)
}

struct Db<'a> {
    file: &'a [u8],
    page_size: usize,
    usable: usize,
    pages: usize,
}

impl<'a> Db<'a> {
    fn open(file: &'a [u8]) -> Result<Self, Error> {
        let header = file
            .get(..HEADER_SIZE)
            .ok_or_else(|| malformed("shorter than the SQLite header"))?;
        if &header[..16] != MAGIC {
            return Err(malformed("no SQLite magic"));
        }
        let raw = usize::from(u16::from_be_bytes([header[16], header[17]]));
        let page_size = if raw == 1 { 65_536 } else { raw };
        if !(512..=65_536).contains(&page_size) || !page_size.is_power_of_two() {
            return Err(malformed(format!("page size {raw}")));
        }
        let usable = page_size
            .checked_sub(usize::from(header[20]))
            .filter(|u| *u >= 480)
            .ok_or_else(|| malformed("reserved space"))?;
        let encoding = u32::from_be_bytes([header[56], header[57], header[58], header[59]]);
        if encoding != UTF8 && encoding != 0 {
            return Err(Error::Unsupported(format!("text encoding {encoding}")));
        }
        if !file.len().is_multiple_of(page_size) {
            return Err(malformed("not whole pages"));
        }
        Ok(Self {
            file,
            page_size,
            usable,
            pages: file.len() / page_size,
        })
    }

    fn page(&self, number: u32) -> Result<&'a [u8], Error> {
        let index = usize::try_from(number)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .filter(|i| *i < self.pages);
        let index = index.ok_or_else(|| malformed(format!("page {number} is not in the file")))?;
        let start = index * self.page_size;
        let file: &'a [u8] = self.file;
        Ok(&file[start..start + self.usable])
    }

    /// `(rowid, payload)` of every cell of the table b-tree at `root`, in rowid order.
    fn table_rows(&self, root: u32) -> Result<Vec<(i64, Vec<u8>)>, Error> {
        let mut out = Vec::new();
        let mut visited = 0usize;
        self.walk(root, 0, &mut visited, &mut out)?;
        Ok(out)
    }

    fn walk(
        &self,
        number: u32,
        depth: usize,
        visited: &mut usize,
        out: &mut Vec<(i64, Vec<u8>)>,
    ) -> Result<(), Error> {
        *visited += 1;
        if depth > MAX_DEPTH || *visited > self.pages {
            return Err(malformed(format!(
                "the b-tree of page {number} is too deep or has a cycle"
            )));
        }
        let page = self.page(number)?;
        let base = if number == SCHEMA_PAGE {
            HEADER_SIZE
        } else {
            0
        };
        let at = |offset: usize, len: usize| {
            page.get(offset..offset + len)
                .ok_or_else(|| malformed(format!("page {number}: offset {offset}")))
        };
        let kind = at(base, 1)?[0];
        let cells = usize::from(u16::from_be_bytes(
            at(base + 3, 2)?
                .try_into()
                .map_err(|_| malformed("cell count"))?,
        ));
        let header_len = match kind {
            LEAF_TABLE => 8,
            INTERIOR_TABLE => 12,
            other => {
                return Err(malformed(format!(
                    "page {number}: type {other:#x} in a table b-tree"
                )));
            }
        };
        for i in 0..cells {
            let pointer = at(base + header_len + 2 * i, 2)?;
            let offset = usize::from(u16::from_be_bytes([pointer[0], pointer[1]]));
            if kind == INTERIOR_TABLE {
                let child = at(offset, 4)?;
                self.walk(
                    u32::from_be_bytes([child[0], child[1], child[2], child[3]]),
                    depth + 1,
                    visited,
                    out,
                )?;
            } else {
                out.push(self.leaf_cell(page, number, offset)?);
            }
        }
        if kind == INTERIOR_TABLE {
            let right = at(base + 8, 4)?;
            self.walk(
                u32::from_be_bytes([right[0], right[1], right[2], right[3]]),
                depth + 1,
                visited,
                out,
            )?;
        }
        Ok(())
    }

    /// A cell of a table leaf: its rowid and its whole payload (with the overflow chain).
    fn leaf_cell(&self, page: &[u8], number: u32, offset: usize) -> Result<(i64, Vec<u8>), Error> {
        let (size, next) = varint(page, offset)
            .ok_or_else(|| malformed(format!("page {number}: payload size")))?;
        let (rowid, next) =
            varint(page, next).ok_or_else(|| malformed(format!("page {number}: rowid")))?;
        let size = usize::try_from(size).map_err(|_| malformed("payload size"))?;
        let rowid = i64::from_ne_bytes(rowid.to_ne_bytes());
        // the part kept on the leaf (file format section 1.6)
        let u = self.usable;
        let max_local = u - 35;
        let min_local = (u - 12) * 32 / 255 - 23;
        let local = if size <= max_local {
            size
        } else {
            let k = min_local + (size - min_local) % (u - 4);
            if k <= max_local { k } else { min_local }
        };
        let mut payload = page
            .get(next..next + local)
            .ok_or_else(|| malformed(format!("page {number}: payload")))?
            .to_vec();
        if local < size {
            let link = page
                .get(next + local..next + local + 4)
                .ok_or_else(|| malformed(format!("page {number}: overflow link")))?;
            let mut overflow = u32::from_be_bytes([link[0], link[1], link[2], link[3]]);
            let mut hops = 0usize;
            while payload.len() < size {
                hops += 1;
                if overflow == 0 || hops > self.pages {
                    return Err(malformed(format!(
                        "page {number}: overflow chain ends early or loops"
                    )));
                }
                let page = self.page(overflow)?;
                let take = (size - payload.len()).min(u - 4);
                payload.extend_from_slice(&page[4..4 + take]);
                overflow = u32::from_be_bytes([page[0], page[1], page[2], page[3]]);
            }
        }
        Ok((rowid, payload))
    }
}

/// SQLite's varint: 1 to 9 bytes, big-endian, 7 bits per byte and 8 in the ninth.
fn varint(data: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for i in 0..9 {
        let byte = *data.get(at + i)?;
        if i == 8 {
            return Some(((value << 8) | u64::from(byte), at + 9));
        }
        value = (value << 7) | u64::from(byte & 0x7F);
        if byte < 0x80 {
            return Some((value, at + i + 1));
        }
    }
    None
}

/// The values of a record (file format section 2.1).
pub fn decode_record(record: &[u8]) -> Result<Vec<Value>, Error> {
    let (header_len, mut at) = varint(record, 0).ok_or_else(|| malformed("record header"))?;
    let header_len = usize::try_from(header_len).map_err(|_| malformed("record header"))?;
    if header_len > record.len() || header_len < at {
        return Err(malformed("record header length"));
    }
    let mut types = Vec::new();
    while at < header_len {
        let (t, next) = varint(record, at).ok_or_else(|| malformed("serial type"))?;
        types.push(t);
        at = next;
    }
    let mut body = header_len;
    let mut values = Vec::with_capacity(types.len());
    for t in types {
        let take = |len: usize| {
            record
                .get(body..body + len)
                .ok_or_else(|| malformed("record body"))
        };
        let (value, len) = match t {
            0 => (Value::Null, 0),
            1..=6 => {
                let len = [0, 1, 2, 3, 4, 6, 8]
                    [usize::try_from(t).map_err(|_| malformed("serial type"))?];
                (Value::Integer(signed(take(len)?)), len)
            }
            7 => {
                let bytes: [u8; 8] = take(8)?.try_into().map_err(|_| malformed("real"))?;
                (Value::Real(f64::from_be_bytes(bytes)), 8)
            }
            8 => (Value::Integer(0), 0),
            9 => (Value::Integer(1), 0),
            10 | 11 => return Err(malformed("reserved serial type")),
            n if n.is_multiple_of(2) => return Err(Error::Unsupported("BLOB value".to_owned())),
            n => {
                let len = usize::try_from((n - 13) / 2).map_err(|_| malformed("text length"))?;
                let text = std::str::from_utf8(take(len)?)
                    .map_err(|_| malformed("text that is not UTF-8"))?;
                (Value::Text(text.to_owned()), len)
            }
        };
        values.push(value);
        body += len;
    }
    Ok(values)
}

/// A big-endian two's-complement integer of 1 to 8 bytes.
fn signed(bytes: &[u8]) -> i64 {
    let negative = bytes.first().is_some_and(|b| b & 0x80 != 0);
    let mut value: u64 = if negative { u64::MAX } else { 0 };
    for b in bytes {
        value = (value << 8) | u64::from(*b);
    }
    i64::from_ne_bytes(value.to_ne_bytes())
}

/// The keywords that end a column's type name (SQLite's column-constraint words).
const CONSTRAINT_WORDS: &[&str] = &[
    "CONSTRAINT",
    "PRIMARY",
    "NOT",
    "NULL",
    "UNIQUE",
    "CHECK",
    "DEFAULT",
    "COLLATE",
    "REFERENCES",
    "GENERATED",
    "AS",
];
/// Words that start a table constraint instead of a column.
const TABLE_CONSTRAINTS: &[&str] = &["CONSTRAINT", "PRIMARY", "UNIQUE", "CHECK", "FOREIGN"];

/// The columns of a `CREATE TABLE` text.
pub fn parse_columns(sql: &str) -> Result<Vec<Column>, String> {
    let open = sql.find('(').ok_or("no column list")?;
    let close = sql
        .rfind(')')
        .filter(|c| *c > open)
        .ok_or("no end of the column list")?;
    let mut columns = Vec::new();
    for item in split_top(&sql[open + 1..close]) {
        let tokens = tokens(item.trim());
        let Some(first) = tokens.first() else {
            continue;
        };
        if TABLE_CONSTRAINTS
            .iter()
            .any(|w| first.eq_ignore_ascii_case(w))
            && !is_quoted(first)
        {
            continue;
        }
        let name = unquote(first);
        let rest: Vec<&str> = tokens[1..].iter().map(String::as_str).collect();
        let type_words: Vec<&str> = rest
            .iter()
            .take_while(|t| !CONSTRAINT_WORDS.iter().any(|w| t.eq_ignore_ascii_case(w)))
            .copied()
            .collect();
        let upper: Vec<String> = rest.iter().map(|t| t.to_ascii_uppercase()).collect();
        let primary = upper.windows(2).any(|w| w[0] == "PRIMARY" && w[1] == "KEY");
        let descending = upper
            .windows(3)
            .any(|w| w[0] == "PRIMARY" && w[1] == "KEY" && w[2] == "DESC");
        let rowid_alias = primary
            && !descending
            && type_words.len() == 1
            && type_words[0].eq_ignore_ascii_case("INTEGER");
        let default = match upper.iter().position(|t| t == "DEFAULT") {
            None => ColumnDefault::None,
            Some(i) => match rest.get(i + 1) {
                Some(token) => default_value(token),
                None => ColumnDefault::Unsupported(String::new()),
            },
        };
        let real = real_affinity(&type_words.join(" "));
        columns.push(Column {
            name,
            rowid_alias,
            real,
            default,
        });
    }
    if columns.is_empty() {
        return Err("no column".to_owned());
    }
    Ok(columns)
}

/// The affinity rules of SQLite (datatype3 section 3.1) in their order, for REAL only.
fn real_affinity(declared: &str) -> bool {
    let upper = declared.to_ascii_uppercase();
    let has = |w: &str| upper.contains(w);
    !has("INT")
        && !has("CHAR")
        && !has("CLOB")
        && !has("TEXT")
        && !has("BLOB")
        && (has("REAL") || has("FLOA") || has("DOUB"))
}

/// The value of a `DEFAULT` token: a number, a quoted string, NULL, a bare word (SQLite takes it as text),
/// each possibly in parentheses.
fn default_value(token: &str) -> ColumnDefault {
    let inner = token
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .unwrap_or(token)
        .trim();
    if inner.eq_ignore_ascii_case("NULL") {
        return ColumnDefault::Literal(Value::Null);
    }
    if let Ok(n) = inner.parse::<i64>() {
        return ColumnDefault::Literal(Value::Integer(n));
    }
    if let Ok(f) = inner.parse::<f64>()
        && f.is_finite()
        && inner
            .chars()
            .all(|c| c.is_ascii_digit() || "+-.eE".contains(c))
    {
        return ColumnDefault::Literal(Value::Real(f));
    }
    if let Some(text) = inner.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        return ColumnDefault::Literal(Value::Text(text.replace("''", "'")));
    }
    // a bare word is text to SQLite, except the CURRENT_* keywords
    if !inner.is_empty()
        && inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !inner.starts_with(|c: char| c.is_ascii_digit())
        && !inner.to_ascii_uppercase().starts_with("CURRENT_")
    {
        return ColumnDefault::Literal(Value::Text(inner.to_owned()));
    }
    ColumnDefault::Unsupported(token.to_owned())
}

/// Splits at commas outside parentheses and quotes.
fn split_top(text: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let (mut depth, mut start, mut quote) = (0usize, 0usize, None::<char>);
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '\'' | '"' | '`' => quote = Some(c),
                '[' => quote = Some(']'),
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    items.push(&text[start..i]);
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    items.push(&text[start..]);
    items
}

/// Words of a column definition; a quoted name or string and a parenthesised group are one token each.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let closing = match c {
            '\'' | '"' | '`' => Some(c),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(end) = closing {
            i += 1;
            while i < chars.len() {
                if chars[i] == end {
                    // a doubled quote is part of the text
                    if end != ']' && chars.get(i + 1) == Some(&end) {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
        } else if c == '(' {
            let mut depth = 0usize;
            while i < chars.len() {
                match chars[i] {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        } else {
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '(' {
                i += 1;
            }
        }
        out.push(chars[start..i].iter().collect());
    }
    out
}

fn is_quoted(token: &str) -> bool {
    token.starts_with(['"', '`', '[', '\''])
}

fn unquote(token: &str) -> String {
    for (open, close) in [('"', '"'), ('`', '`'), ('[', ']'), ('\'', '\'')] {
        if let Some(inner) = token.strip_prefix(open).and_then(|t| t.strip_suffix(close)) {
            return if open == '[' {
                inner.to_owned()
            } else {
                inner.replace(&format!("{close}{close}"), &close.to_string())
            };
        }
    }
    token.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_names_defaults_and_rowid_aliases_come_from_the_create_text() {
        let sql = "CREATE TABLE EVENTGIFT_MANAGER (\n    ID INTEGER PRIMARY KEY AUTOINCREMENT\n UNIQUE NOT NULL,\n    ServerID DEFAULT (0) NOT NULL,\n    \"Event Name\" TEXT DEFAULT NonamedEvent NOT NULL,\n    [Rate] REAL DEFAULT (0.5),\n    Note TEXT DEFAULT 'it''s', Big INTEGER PRIMARY KEY DESC, PRIMARY KEY (ID), UNIQUE (ServerID))";
        let columns = parse_columns(sql).unwrap_or_default();
        let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["ID", "ServerID", "Event Name", "Rate", "Note", "Big"]
        );
        assert!(columns[0].rowid_alias);
        assert!(!columns[5].rowid_alias, "DESC is no alias");
        assert_eq!(
            columns[1].default,
            ColumnDefault::Literal(Value::Integer(0))
        );
        assert_eq!(
            columns[2].default,
            ColumnDefault::Literal(Value::Text("NonamedEvent".to_owned()))
        );
        assert_eq!(columns[3].default, ColumnDefault::Literal(Value::Real(0.5)));
        assert_eq!(
            columns[4].default,
            ColumnDefault::Literal(Value::Text("it's".to_owned()))
        );
        assert_eq!(columns[0].default, ColumnDefault::None);
        assert!(
            columns[3].real && !columns[0].real && !columns[1].real,
            "REAL affinity only for Rate"
        );
        assert!(
            real_affinity("DOUBLE PRECISION")
                && real_affinity("FLOAT")
                && !real_affinity("FLOATING POINT")
                && !real_affinity("")
        );
    }

    #[test]
    fn a_record_decodes_every_serial_type_it_may_hold() {
        // header: size 7, types NULL, int8, int16, 0, 1, text of 2
        let record = [7u8, 0, 1, 2, 8, 9, 17, 0xFF, 0x01, 0x00, b'h', b'i'];
        assert_eq!(
            decode_record(&record).unwrap_or_default(),
            [
                Value::Null,
                Value::Integer(-1),
                Value::Integer(256),
                Value::Integer(0),
                Value::Integer(1),
                Value::Text("hi".to_owned())
            ]
        );
        assert!(
            matches!(decode_record(&[2, 14, 0]), Err(Error::Unsupported(_))),
            "a BLOB is refused"
        );
        assert!(
            matches!(decode_record(&[2, 7]), Err(Error::Malformed(_))),
            "a cut record is refused"
        );
    }

    #[test]
    fn a_varint_of_nine_bytes_keeps_eight_bits_in_the_last() {
        assert_eq!(varint(&[0x81, 0x00], 0), Some((128, 2)));
        assert_eq!(varint(&[0xFF; 9], 0), Some((u64::MAX, 9)));
        assert_eq!(varint(&[0x81], 0), None);
    }
}
