//! The client's own database schema: the `CREATE TABLE` statements of `sqlite_master`.

use std::collections::BTreeMap;

/// A client table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// Column to its declaration, with single spaces: `INTEGER NOT NULL`.
    pub columns: BTreeMap<String, String>,
    /// The columns of the primary key, in key order.
    pub primary_key: Vec<String>,
}

/// The tables by name.
pub type Tables = BTreeMap<String, Table>;

/// What happened to a table of the client's schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaChange {
    /// Only the newer client has the table, with these columns.
    TableAdded(Vec<String>),
    /// Only the older client has the table.
    TableRemoved,
    /// Only the newer client has the column.
    ColumnAdded {
        /// The column.
        column: String,
        /// Its declaration.
        declaration: String,
    },
    /// Only the older client has the column.
    ColumnRemoved {
        /// The column.
        column: String,
    },
    /// The declaration differs.
    ColumnChanged {
        /// The column.
        column: String,
        /// Its declaration in the older client.
        from: String,
        /// Its declaration in the newer client.
        to: String,
    },
}

/// One difference of the client's schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaDiff {
    /// The client table.
    pub table: String,
    /// What happened.
    pub change: SchemaChange,
}

/// First words of a table constraint, which is no column.
const CONSTRAINTS: [&str; 5] = ["PRIMARY", "UNIQUE", "FOREIGN", "CHECK", "CONSTRAINT"];

/// Compares two schemas, table by table.
pub(super) fn diff(from: &Tables, to: &Tables) -> Vec<SchemaDiff> {
    let mut out = Vec::new();
    let mut add = |table: &str, change| {
        out.push(SchemaDiff {
            table: table.to_owned(),
            change,
        });
    };
    for (name, old) in from {
        let Some(new) = to.get(name) else {
            add(name, SchemaChange::TableRemoved);
            continue;
        };
        for (column, declaration) in &old.columns {
            let column = column.clone();
            match new.columns.get(&column) {
                None => add(name, SchemaChange::ColumnRemoved { column }),
                Some(now) if now != declaration => add(
                    name,
                    SchemaChange::ColumnChanged {
                        column,
                        from: declaration.clone(),
                        to: now.clone(),
                    },
                ),
                Some(_) => {}
            }
        }
        for (column, declaration) in &new.columns {
            if !old.columns.contains_key(column) {
                add(
                    name,
                    SchemaChange::ColumnAdded {
                        column: column.clone(),
                        declaration: declaration.clone(),
                    },
                );
            }
        }
    }
    for (name, new) in to {
        if !from.contains_key(name) {
            let columns = new.columns.keys().cloned().collect();
            add(name, SchemaChange::TableAdded(columns));
        }
    }
    out
}

/// Reads the `CREATE TABLE` statements of a schema text. Other statements (indexes) are passed over.
/// The error says which table could not be read.
pub fn parse(text: &str) -> Result<Tables, String> {
    let tokens = tokens(text);
    let mut tables = Tables::new();
    let mut rest = tokens.as_slice();
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        if !(first.is("CREATE") && tail.first().is_some_and(|t| t.is("TABLE"))) {
            continue;
        }
        let mut after = tail.get(1..).unwrap_or_default();
        if after.first().is_some_and(|t| t.is("IF")) {
            after = after.get(3..).unwrap_or_default();
        }
        let Some((name, body)) = after.split_first() else {
            return Err("CREATE TABLE without a name".to_owned());
        };
        let (items, tail) =
            list(body).ok_or_else(|| format!("table {}: no closed column list", name.text))?;
        let table = table(&items);
        if table.columns.is_empty() {
            return Err(format!("table {}: no columns read", name.text));
        }
        tables.insert(name.text.clone(), table);
        rest = tail;
    }
    if tables.is_empty() {
        return Err("no CREATE TABLE statement found".to_owned());
    }
    Ok(tables)
}

fn table(items: &[Vec<Token>]) -> Table {
    let mut table = Table::default();
    for item in items {
        let Some((first, declaration)) = item.split_first() else {
            continue;
        };
        let has_key = item
            .windows(2)
            .any(|w| matches!(w, [a, b] if a.is("PRIMARY") && b.is("KEY")));
        if !first.quoted && CONSTRAINTS.iter().any(|word| first.is(word)) {
            if has_key {
                let start = item.iter().position(|t| t.is("(")).unwrap_or(item.len());
                let columns = list(item.get(start..).unwrap_or_default());
                let columns = columns.map(|(columns, _)| columns).unwrap_or_default();
                table.primary_key = columns
                    .iter()
                    .filter_map(|c| c.first().map(|t| t.text.clone()))
                    .collect();
            }
            continue;
        }
        if has_key {
            table.primary_key = vec![first.text.clone()];
        }
        let words: Vec<&str> = declaration.iter().map(|t| t.text.as_str()).collect();
        table.columns.insert(first.text.clone(), words.join(" "));
    }
    table
}

/// The items of a list in parentheses that starts at the first token, and the tokens behind it.
fn list(tokens: &[Token]) -> Option<(Vec<Vec<Token>>, &[Token])> {
    tokens.first().filter(|t| t.is("("))?;
    let mut items = vec![Vec::new()];
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate() {
        if token.is("(") {
            depth += 1;
            if depth == 1 {
                continue;
            }
        } else if token.is(")") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((items, tokens.get(index + 1..).unwrap_or_default()));
            }
        } else if token.is(",") && depth == 1 {
            items.push(Vec::new());
            continue;
        }
        if let Some(item) = items.last_mut() {
            item.push(token.clone());
        }
    }
    None
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    quoted: bool,
}

impl Token {
    fn is(&self, word: &str) -> bool {
        !self.quoted && self.text.eq_ignore_ascii_case(word)
    }
}

/// Words, names in quotes, and single punctuation marks; comments are left out.
fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let close = match c {
            '"' | '\'' | '`' => Some(c),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close) = close {
            let mut name = String::new();
            while let Some(inner) = chars.next() {
                if inner == close {
                    // A doubled quote is the quote itself.
                    if close != ']' && chars.peek() == Some(&close) {
                        chars.next();
                    } else {
                        break;
                    }
                }
                name.push(inner);
            }
            out.push(Token {
                text: name,
                quoted: true,
            });
        } else if c == '-' && chars.peek() == Some(&'-') {
            chars.by_ref().find(|c| *c == '\n');
        } else if is_word(c) {
            let mut word = String::from(c);
            while let Some(next) = chars.next_if(|c| is_word(*c)) {
                word.push(next);
            }
            out.push(Token {
                text: word,
                quoted: false,
            });
        } else if !c.is_whitespace() {
            out.push(Token {
                text: c.to_string(),
                quoted: false,
            });
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$')
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
