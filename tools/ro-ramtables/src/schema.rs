//! The client game database schema (`sqlite_master_game_db.sql`): table names, column names in
//! declaration order, declared types and root pages. Only `CREATE TABLE` statements are used.

use crate::error::{Error, Result};

/// One column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Name as declared (quotes removed).
    pub name: String,
    /// Declared type text, upper case (may be empty).
    pub decl_type: String,
    /// `INTEGER PRIMARY KEY`: the column is the rowid (stored as NULL in the record).
    pub rowid_alias: bool,
}

/// One table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Table name.
    pub name: String,
    /// Columns in declaration order.
    pub columns: Vec<Column>,
    /// Root page from the `-- table <name> rootpage=<n>` comment, if present.
    pub root_page: Option<u32>,
}

impl Table {
    /// The column whose name equals `name` ignoring ASCII case (SQLite and UE both match names this way).
    pub fn column_ci(&self, name: &str) -> Option<&Column> {
        self.columns
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }
}

/// The parsed schema.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    /// Tables in file order.
    pub tables: Vec<Table>,
}

const CONSTRAINT_STARTS: [&str; 5] = ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"];
const TYPE_ENDS: [&str; 11] = [
    "NOT",
    "NULL",
    "DEFAULT",
    "PRIMARY",
    "UNIQUE",
    "REFERENCES",
    "CHECK",
    "COLLATE",
    "CONSTRAINT",
    "GENERATED",
    "AS",
];

impl Schema {
    /// The table with this exact name.
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.name == name)
    }

    /// Parses schema text.
    pub fn parse(text: &str) -> Result<Self> {
        let mut tables = Vec::new();
        let mut rest = text;
        let mut pending_root: Option<(String, u32)> = None;
        while !rest.is_empty() {
            let line_end = rest.find('\n').map_or(rest.len(), |i| i + 1);
            let line = rest.get(..line_end).unwrap_or_default();
            let trimmed = line.trim_start();
            if let Some(comment) = trimmed.strip_prefix("-- table ") {
                pending_root = parse_root_comment(comment);
                rest = rest.get(line_end..).unwrap_or_default();
                continue;
            }
            if starts_with_ci(trimmed, "CREATE TABLE") {
                let start = text.len() - rest.len() + (line.len() - trimmed.len());
                let (table, used) = parse_create(text.get(start..).unwrap_or_default())?;
                let root = pending_root
                    .take()
                    .filter(|(n, _)| *n == table.name)
                    .map(|(_, r)| r);
                tables.push(Table {
                    root_page: root,
                    ..table
                });
                rest = text.get(start + used..).unwrap_or_default();
                continue;
            }
            rest = rest.get(line_end..).unwrap_or_default();
        }
        if tables.is_empty() {
            return Err(Error::Schema("no CREATE TABLE statement".into()));
        }
        Ok(Self { tables })
    }
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

fn parse_root_comment(c: &str) -> Option<(String, u32)> {
    let mut it = c.split_whitespace();
    let name = it.next()?.to_owned();
    let root = it.next()?.strip_prefix("rootpage=")?.parse().ok()?;
    Some((name, root))
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let inner = s
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .or_else(|| s.strip_prefix('"').and_then(|x| x.strip_suffix('"')))
        .or_else(|| s.strip_prefix('`').and_then(|x| x.strip_suffix('`')))
        .or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')));
    inner.unwrap_or(s).to_owned()
}

/// Parses `CREATE TABLE name (...)` at the start of `s`; returns the table and the bytes consumed.
fn parse_create(s: &str) -> Result<(Table, usize)> {
    let open = s
        .find('(')
        .ok_or_else(|| Error::Schema("CREATE TABLE without '('".into()))?;
    let head = s.get("CREATE TABLE".len()..open).unwrap_or_default();
    let name = unquote(head);
    if name.is_empty() {
        return Err(Error::Schema("CREATE TABLE without a name".into()));
    }
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut end = None;
    for (i, c) in s.char_indices().skip_while(|(i, _)| *i < open) {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '[' => {
                quote = Some(']');
                cur.push(c);
            }
            '(' => {
                depth += 1;
                if depth > 1 {
                    cur.push(c);
                }
            }
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    parts.push(std::mem::take(&mut cur));
                    end = Some(i + 1);
                    break;
                }
                cur.push(c);
            }
            ',' if depth == 1 => parts.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    let end = end.ok_or_else(|| Error::Schema(format!("{name}: unterminated column list")))?;
    let mut columns = Vec::new();
    for p in parts {
        let words = split_words(&p);
        let Some(first) = words.first() else { continue };
        if CONSTRAINT_STARTS
            .iter()
            .any(|k| first.eq_ignore_ascii_case(k))
        {
            continue;
        }
        let decl: Vec<&str> = words
            .iter()
            .skip(1)
            .take_while(|w| !TYPE_ENDS.iter().any(|k| w.eq_ignore_ascii_case(k)))
            .map(String::as_str)
            .collect();
        let decl_type = decl.join(" ").to_ascii_uppercase();
        let primary = words.iter().any(|w| w.eq_ignore_ascii_case("PRIMARY"));
        columns.push(Column {
            name: unquote(first),
            rowid_alias: primary && decl_type == "INTEGER",
            decl_type,
        });
    }
    if columns.is_empty() {
        return Err(Error::Schema(format!("{name}: no columns")));
    }
    Ok((
        Table {
            name,
            columns,
            root_page: None,
        },
        end,
    ))
}

/// Splits a column definition into words, keeping quoted names and parenthesised groups together.
fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut depth = 0usize;
    for c in s.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '[' => {
                quote = Some(']');
                cur.push(c);
            }
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                cur.push(c);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_columns_types_constraints_and_root_pages() {
        let sql = "-- table T rootpage=7\nCREATE TABLE T (\n    Id INTEGER NOT NULL UNIQUE PRIMARY KEY,\n    [Desc] TEXT NOT NULL DEFAULT DescriptionText,\n    Value INTEGER NOT NULL DEFAULT (0), Name CHAR (128),\n    PRIMARY KEY (Id)\n);\nCREATE INDEX i ON T(Id);\nCREATE TABLE \"U\" (a, b REAL DEFAULT ('x,y'))";
        let s = Schema::parse(sql).unwrap();
        let t = s.table("T").unwrap();
        let names: Vec<_> = t.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Id", "Desc", "Value", "Name"]);
        assert_eq!(t.columns[3].decl_type, "CHAR (128)");
        assert_eq!(t.root_page, Some(7));
        let u = s.table("U").unwrap();
        assert_eq!(u.columns.len(), 2);
        assert_eq!(u.columns[1].decl_type, "REAL");
        assert_eq!(u.root_page, None);
    }

    #[test]
    fn empty_text_is_an_error() {
        assert!(Schema::parse("-- nothing").is_err());
    }
}
