/// Database errors. No variant carries the connection URL: connection failures are rendered to a
/// string with the URL's password removed (R-SEC-1).
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The URL could not be parsed or the server could not be reached or refused the login.
    #[error("database connection failed: {0}")]
    Connect(String),
    #[error("database query failed: {0}")]
    Query(#[from] sqlx::Error),
    /// The commit of a transaction failed in transport (the connection broke): the database may
    /// hold the transaction or not (it may have committed before the break). A commit the database
    /// itself rejected committed nothing and is [`Self::Query`] ([`Self::commit`]). Classified like
    /// [`Self::Query`]; a caller whose transaction writes something relative must not run it again
    /// as it was (K173 (1): a character save's item decrements).
    #[error("database commit failed, its outcome is unknown: {0}")]
    CommitUnknown(sqlx::Error),
    #[error("database migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    /// The tracking rows stand on the archived migration chain in a way the baseline cannot take
    /// over (decision K100), or the baseline itself is missing.
    #[error("migration baseline: {0}")]
    ArchivedChain(String),
    /// A setting that must be a boolean holds something else (a typo must not silently mean `false`).
    #[error(
        "setting `{key}` is `{value}`, which is not a boolean (accepted: true/false, yes/no, on/off, 1/0)"
    )]
    InvalidBool { key: String, value: String },
    /// An update that must hit one row hit none.
    #[error("no such {0}")]
    NoSuchRow(&'static str),
    /// A stored value the type of its column cannot hold (the database CHECKs make this a bug).
    #[error("stored value of `{0}` is not valid")]
    StoredValue(&'static str),
}

impl DbError {
    /// How a failed statement may end if it is tried again (spec 11.4: the persistence writer
    /// retries [`Failure::Unreachable`] for as long as it runs, [`Failure::Contended`] a bounded
    /// number of times, and never retries [`Failure::Permanent`]).
    pub fn failure(&self) -> Failure {
        match self {
            Self::Connect(_) => Failure::Unreachable,
            Self::Query(e) | Self::CommitUnknown(e) => failure_of_sqlx(e),
            Self::Migrate(_)
            | Self::ArchivedChain(_)
            | Self::InvalidBool { .. }
            | Self::NoSuchRow(_)
            | Self::StoredValue(_) => Failure::Permanent,
        }
    }

    /// Whether the same statement may succeed later without any change
    /// ([`DbError::failure`] is not [`Failure::Permanent`]).
    pub fn is_transient(&self) -> bool {
        self.failure() != Failure::Permanent
    }

    /// The error of a failed commit: a transport failure (the connection broke, the driver lost
    /// track of it) leaves open whether the database committed ([`Self::CommitUnknown`]), and so does a
    /// server that ends the connection instead of answering; any other error is the database's definite
    /// answer ([`Self::Query`]: nothing was committed).
    pub fn commit(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::Protocol(_)
            | sqlx::Error::WorkerCrashed
            | sqlx::Error::PoolClosed => Self::CommitUnknown(error),
            // The server ends this connection instead of answering the COMMIT: it says nothing about the
            // commit, which may stand already (a shutdown while the commit waited for a standby).
            sqlx::Error::Database(ref db)
                if db.code().is_some_and(|code| ends_the_connection(&code)) =>
            {
                Self::CommitUnknown(error)
            }
            other => Self::Query(other),
        }
    }

    /// Builds a `Connect` error from any error text, with the password of `url` removed.
    pub(crate) fn connect(cause: &dyn std::fmt::Display, url: &str) -> Self {
        let mut message = cause.to_string();
        for secret in passwords_of(url) {
            message = message.replace(&secret, "***");
        }
        Self::Connect(message)
    }
}

/// The kind of a database failure, as [`DbError::failure`] classifies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The server could not be reached or the connection broke: every statement fails alike until
    /// it is back. Nothing about the statement or its row is wrong.
    Unreachable,
    /// The server refused this statement for a passing reason that may be specific to its row (a
    /// statement timeout behind another transaction's row lock, a serialization failure, a
    /// deadlock) or the driver saw an unexpected message. Worth a few more attempts, not endless
    /// ones: the row itself may be the reason.
    Contended,
    /// The statement fails the same way again (a constraint the row breaks, a missing row, a
    /// decode error, a bad statement).
    Permanent,
}

/// The failure kind of a driver error.
fn failure_of_sqlx(e: &sqlx::Error) -> Failure {
    match e {
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::PoolTimedOut
        | sqlx::Error::PoolClosed
        | sqlx::Error::WorkerCrashed => Failure::Unreachable,
        // A message the driver did not expect: a broken connection or a statement-specific
        // fault; retried a bounded number of times.
        sqlx::Error::Protocol(_) => Failure::Contended,
        sqlx::Error::Database(db) => db
            .code()
            .map_or(Failure::Permanent, |code| failure_of_sqlstate(&code)),
        _ => Failure::Permanent,
    }
}

/// Whether a SQLSTATE says that the server ends the connection: class 08 connection exception, 57P01
/// admin shutdown, 57P02 crash shutdown.
fn ends_the_connection(code: &str) -> bool {
    code.starts_with("08") || matches!(code, "57P01" | "57P02")
}

/// The failure kind of a SQLSTATE (PostgreSQL appendix A):
/// - unreachable: class 08 connection exception, class 53 insufficient resources (e.g. 53100 disk
///   full, 53300 too many connections), 57P01 admin shutdown, 57P02 crash shutdown, 57P03 cannot
///   connect now, and what a server says that is being replaced, restored or has lost its disk, where
///   nothing is wrong with the statement (Phase 8 Task 11: the writer drops a permanent failure, so
///   each of these lost every save it met): 25006 read-only transaction (a standby), class 28
///   (the login is refused), 3D000 and 57P04 (the database is gone), class 58 system error (e.g.
///   58030 I/O error);
/// - contended: 57014 query canceled (a statement timeout), 40001 serialization failure, 40P01
///   deadlock detected;
/// - everything else is permanent.
fn failure_of_sqlstate(code: &str) -> Failure {
    if ends_the_connection(code)
        || ["28", "53", "58"]
            .iter()
            .any(|class| code.starts_with(class))
        || matches!(code, "25006" | "3D000" | "57P03" | "57P04")
    {
        Failure::Unreachable
    } else if matches!(code, "57014" | "40001" | "40P01") {
        Failure::Contended
    } else {
        Failure::Permanent
    }
}

/// The passwords of a `scheme://user:password@host/...?password=...` URL, raw and percent-decoded.
fn passwords_of(url: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Some((_, rest)) = url.split_once("://") else {
        return found;
    };
    let (before_query, query) = rest.split_once('?').unwrap_or((rest, ""));
    let authority = before_query.split('/').next().unwrap_or("");
    if let Some((userinfo, _)) = authority.rsplit_once('@')
        && let Some((_, password)) = userinfo.split_once(':')
    {
        found.push(password.to_owned());
    }
    for pair in query.split('&') {
        if let Some(("password", value)) = pair.split_once('=') {
            found.push(value.to_owned());
        }
    }
    let mut all = Vec::new();
    for raw in found.into_iter().filter(|p| !p.is_empty()) {
        let decoded = percent_decode(&raw);
        all.push(raw);
        all.push(decoded);
    }
    all.sort();
    all.dedup();
    // Longest first, so a secret that contains another one is replaced whole.
    all.sort_by_key(|p| std::cmp::Reverse(p.len()));
    all
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (b, hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(value)) => {
                out.push(value);
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real sqlx error whose text contains the URL (as a failing connect could report it).
    fn sqlx_error_echoing(url: &str) -> sqlx::Error {
        sqlx::Error::Configuration(format!("cannot use {url}").into())
    }

    #[test]
    fn connection_failures_are_unreachable() {
        assert_eq!(
            DbError::Connect("refused".to_owned()).failure(),
            Failure::Unreachable
        );
        for e in [
            sqlx::Error::Io(std::io::Error::from(std::io::ErrorKind::ConnectionRefused)),
            sqlx::Error::PoolTimedOut,
            sqlx::Error::PoolClosed,
            sqlx::Error::WorkerCrashed,
        ] {
            let e = DbError::Query(e);
            assert_eq!(e.failure(), Failure::Unreachable, "{e}");
            assert!(e.is_transient());
        }
    }

    #[test]
    fn an_unexpected_driver_message_is_contended() {
        let e = DbError::Query(sqlx::Error::Protocol("unexpected message".to_owned()));
        assert_eq!(e.failure(), Failure::Contended);
        assert!(e.is_transient());
    }

    #[test]
    fn errors_that_repeat_are_permanent() {
        for e in [
            DbError::NoSuchRow("character"),
            DbError::StoredValue("skill_points"),
            DbError::Query(sqlx::Error::RowNotFound),
            DbError::Query(sqlx::Error::ColumnNotFound("x".to_owned())),
        ] {
            assert_eq!(e.failure(), Failure::Permanent, "{e}");
            assert!(!e.is_transient());
        }
    }

    /// A database's own answer to a statement (a SQLSTATE), as Postgres reports one.
    #[derive(Debug)]
    struct Answer(&'static str);

    impl std::fmt::Display for Answer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "database answered {}", self.0)
        }
    }

    impl std::error::Error for Answer {}

    impl sqlx::error::DatabaseError for Answer {
        fn message(&self) -> &str {
            "database answered"
        }

        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(std::borrow::Cow::Borrowed(self.0))
        }

        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }

        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
        }
    }

    /// K173 (1), fix round 1 M-1: only a transport failure of a commit leaves its outcome unknown;
    /// the database's own answer (here a serialization failure and a unique violation at the
    /// commit) is a definite rejection.
    #[test]
    fn only_a_transport_failure_of_a_commit_is_unknown() {
        for e in [
            sqlx::Error::Io(std::io::Error::from(std::io::ErrorKind::ConnectionReset)),
            sqlx::Error::Tls("handshake".into()),
            sqlx::Error::Protocol("unexpected message".to_owned()),
            sqlx::Error::WorkerCrashed,
            sqlx::Error::PoolClosed,
        ] {
            let text = e.to_string();
            assert!(
                matches!(DbError::commit(e), DbError::CommitUnknown(_)),
                "{text}"
            );
        }
        for code in ["40001", "23505"] {
            let e = DbError::commit(sqlx::Error::Database(Box::new(Answer(code))));
            assert!(matches!(e, DbError::Query(_)), "{code}: {e}");
        }
    }

    /// Phase 8 Task 11: a server that ends the connection instead of answering the COMMIT leaves the
    /// outcome open. Taken for a rejection, the writer would run the character save again with its item
    /// decrements and take the pieces twice. (An item transaction takes every error of its commit as
    /// unknown already.)
    #[test]
    fn a_commit_the_server_shut_down_on_is_unknown() {
        for code in ["57P01", "57P02", "08006"] {
            let e = DbError::commit(sqlx::Error::Database(Box::new(Answer(code))));
            assert!(matches!(e, DbError::CommitUnknown(_)), "{code}: {e}");
            assert_eq!(e.failure(), Failure::Unreachable, "{code}");
        }
        // A full disk at the commit is the database's answer: nothing was committed.
        let e = DbError::commit(sqlx::Error::Database(Box::new(Answer("53100"))));
        assert!(matches!(e, DbError::Query(_)), "{e}");
    }

    /// K173 (1), fix round 1 M-2: a commit whose outcome is unknown is classified like the driver
    /// error it carries, so the writer retries it (without its relative writes) or drops it.
    #[test]
    fn a_commit_whose_outcome_is_unknown_is_classified_like_its_driver_error() {
        for e in [
            sqlx::Error::Io(std::io::Error::from(std::io::ErrorKind::ConnectionReset)),
            sqlx::Error::Tls("handshake".into()),
            sqlx::Error::PoolClosed,
            sqlx::Error::WorkerCrashed,
        ] {
            let e = DbError::CommitUnknown(e);
            assert_eq!(e.failure(), Failure::Unreachable, "{e}");
            assert!(e.is_transient(), "{e}");
        }
        let e = DbError::CommitUnknown(sqlx::Error::Protocol("unexpected message".to_owned()));
        assert_eq!(e.failure(), Failure::Contended);
        assert!(e.is_transient());
        let e = DbError::CommitUnknown(sqlx::Error::RowNotFound);
        assert_eq!(e.failure(), Failure::Permanent);
        assert!(!e.is_transient());
    }

    #[test]
    fn sqlstates_by_failure_kind() {
        for code in [
            "08000", "08006", "53300", "53100", "57P01", "57P02", "57P03",
        ] {
            assert_eq!(failure_of_sqlstate(code), Failure::Unreachable, "{code}");
        }
        // Phase 8 Task 11: a standby, a refused login, a database that is gone, a broken disk.
        for code in ["25006", "28P01", "28000", "3D000", "57P04", "58030"] {
            assert_eq!(failure_of_sqlstate(code), Failure::Unreachable, "{code}");
        }
        for code in ["57014", "40001", "40P01"] {
            assert_eq!(failure_of_sqlstate(code), Failure::Contended, "{code}");
        }
        // check, unique and foreign key violations, numeric out of range, syntax error, undefined table
        for code in ["23514", "23505", "23503", "22003", "42601", "42P01"] {
            assert_eq!(failure_of_sqlstate(code), Failure::Permanent, "{code}");
        }
    }

    #[test]
    fn password_is_removed_raw_and_decoded() {
        let url = "postgres://u:p%40ss%2Fw@127.0.0.1:5432/db?sslmode=disable";
        let err = DbError::connect(&"bad p%40ss%2Fw and p@ss/w", url);
        let text = err.to_string();
        assert!(
            !text.contains("p%40ss%2Fw") && !text.contains("p@ss/w"),
            "{text}"
        );
        assert!(text.contains("***"));
    }

    #[test]
    fn password_in_a_real_sqlx_error_is_removed_in_display_and_debug() {
        for url in [
            "postgres://u:Sup3rSecret@127.0.0.1:5432/db",
            "postgres://u:Sup3r%40Secret@127.0.0.1:5432/db",
            "postgres://u@127.0.0.1:5432/db?password=Sup3rSecret&sslmode=disable",
            "postgres://u@127.0.0.1:5432/db?sslmode=disable&password=Sup3r%40Secret",
        ] {
            let err = DbError::connect(&sqlx_error_echoing(url), url);
            for text in [err.to_string(), format!("{err:?}")] {
                assert!(
                    !text.contains("Sup3rSecret")
                        && !text.contains("Sup3r%40Secret")
                        && !text.contains("Sup3r@Secret"),
                    "{url}: {text}"
                );
                assert!(text.contains("***"), "{url}: {text}");
            }
        }
    }

    #[test]
    fn url_without_password_leaves_message_alone() {
        for url in [
            "postgres://u@127.0.0.1/db",
            "postgres://127.0.0.1/db",
            "nonsense",
            "postgres://u:@h/db",
            "postgres://u@h/db?password=",
        ] {
            let err = DbError::connect(&"plain message", url);
            assert!(err.to_string().ends_with("plain message"));
        }
    }
}
