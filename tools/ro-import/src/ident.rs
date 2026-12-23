//! Names of database objects: the strict pattern for names that come from mapping files, and quoting.

use std::fmt;

/// Longest identifier PostgreSQL keeps, in bytes.
const MAX_IDENTIFIER_BYTES: usize = 63;

/// `true` for `^[a-z][a-z0-9_]*$` with at most 63 bytes (naming standard N-2).
pub fn is_identifier(name: &str) -> bool {
    name.len() <= MAX_IDENTIFIER_BYTES
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// `name` as a quoted SQL identifier. Safe for any name, also one read from the database catalog.
pub fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The two schemas of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Schema {
    /// Static game content.
    Content,
    /// Dynamic data written by the server.
    Game,
}

impl Schema {
    /// The schema name in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Game => "game",
        }
    }
}

/// A schema-qualified table name that passed [`is_identifier`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableName {
    schema: Schema,
    table: String,
}

impl TableName {
    /// Parses `content.<table>` or `game.<table>`; `None` for anything else.
    pub fn parse(qualified: &str) -> Option<Self> {
        let (schema, table) = qualified.split_once('.')?;
        let schema = match schema {
            "content" => Schema::Content,
            "game" => Schema::Game,
            _ => return None,
        };
        is_identifier(table).then(|| Self {
            schema,
            table: table.to_owned(),
        })
    }

    /// The schema.
    pub fn schema(&self) -> Schema {
        self.schema
    }

    /// The table name without the schema.
    pub fn table(&self) -> &str {
        &self.table
    }

    /// The quoted, schema-qualified name for SQL text.
    pub fn quoted(&self) -> String {
        format!("{}.{}", quote(self.schema.as_str()), quote(&self.table))
    }
}

impl fmt::Display for TableName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.schema.as_str(), self.table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_follow_the_strict_pattern() {
        for good in ["a", "level_exp", "ext2", &"a".repeat(63)] {
            assert!(is_identifier(good), "{good}");
        }
        for bad in [
            "",
            "Level",
            "1a",
            "_x",
            "a-b",
            "a b",
            "a\"; drop table x; --",
            "é",
            "a.b",
            &"a".repeat(64),
        ] {
            assert!(!is_identifier(bad), "{bad}");
        }
    }

    #[test]
    fn quoting_doubles_embedded_quotes() {
        assert_eq!(quote("a"), "\"a\"");
        assert_eq!(quote("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn table_names_need_a_known_schema() {
        assert_eq!(
            TableName::parse("content.level_exp").map(|t| t.quoted()),
            Some("\"content\".\"level_exp\"".to_owned())
        );
        for bad in [
            "level_exp",
            "public.x",
            "content.",
            "content.A",
            "content.a.b",
        ] {
            assert_eq!(TableName::parse(bad), None, "{bad}");
        }
    }
}
