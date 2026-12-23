//! Looks for credentials in source files. Reports kinds and counts, never values (R-SEC-1).

use std::fmt;

/// What was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FindingKind {
    /// The start of a JSON Web Token: the base64 of `{"`.
    Jwt,
    /// The words "session key" in any spelling.
    SessionKey,
    /// An e-mail address.
    Email,
}

impl FindingKind {
    const ALL: [Self; 3] = [Self::Jwt, Self::SessionKey, Self::Email];

    /// `true` if the snapshot must not be taken. An e-mail address is reported only: a game text may
    /// contain a public contact address.
    pub fn is_credential(self) -> bool {
        self != Self::Email
    }
}

/// How often a kind occurs in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Path in the snapshot.
    pub file: String,
    pub kind: FindingKind,
    pub count: usize,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            FindingKind::Jwt => "JSON Web Token",
            FindingKind::SessionKey => "session key",
            FindingKind::Email => "e-mail address",
        };
        write!(f, "{}: {kind} x {}", self.file, self.count)
    }
}

/// Counts per kind, filled line by line.
#[derive(Debug, Default)]
pub(super) struct Scanner {
    jwt: usize,
    session_key: usize,
    email: usize,
}

impl Scanner {
    /// Scans one line.
    pub fn line(&mut self, line: &[u8]) {
        for (i, &byte) in line.iter().enumerate() {
            let rest = line.get(i..).unwrap_or_default();
            match byte {
                b'e' if rest.starts_with(b"eyJ") => self.jwt += 1,
                b's' | b'S' if is_session_key(rest) => self.session_key += 1,
                b'@' if is_email(line.get(..i).unwrap_or_default(), rest) => self.email += 1,
                _ => {}
            }
        }
    }

    /// The findings of the scanned file.
    pub fn finish(self, file: &str) -> Vec<Finding> {
        FindingKind::ALL
            .into_iter()
            .map(|kind| Finding {
                file: file.to_owned(),
                kind,
                count: match kind {
                    FindingKind::Jwt => self.jwt,
                    FindingKind::SessionKey => self.session_key,
                    FindingKind::Email => self.email,
                },
            })
            .filter(|f| f.count > 0)
            .collect()
    }
}

/// `session key`, `session_key`, `session-key`, `sessionkey`, in any case.
fn is_session_key(text: &[u8]) -> bool {
    let starts = |t: &[u8], word: &[u8]| {
        t.get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word))
    };
    let Some(rest) = text.get(b"session".len()..) else {
        return false;
    };
    let rest = match rest.first() {
        Some(b' ' | b'_' | b'-') => rest.get(1..).unwrap_or_default(),
        _ => rest,
    };
    starts(text, b"session") && starts(rest, b"key")
}

/// `before` ends with a local part and `at` is `@domain.tld`, the last label with two letters or more.
fn is_email(before: &[u8], at: &[u8]) -> bool {
    let is_local = |b: &u8| b.is_ascii_alphanumeric() || b"._%+-".contains(b);
    let is_domain = |b: &&u8| b.is_ascii_alphanumeric() || b".-".contains(b);
    if !before.last().is_some_and(is_local) {
        return false;
    }
    let length = at.iter().skip(1).take_while(is_domain).count();
    let domain = at.get(1..=length).unwrap_or_default();
    let mut labels = domain
        .split(|&b| b == b'.')
        .filter(|label| !label.is_empty());
    let first = labels.next();
    let last = labels.next_back();
    first.is_some() && last.is_some_and(|l| l.len() >= 2 && l.iter().all(u8::is_ascii_alphabetic))
}
