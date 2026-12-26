//! The errors of the script host. None of them reaches the tick: loading reports a [`ScriptError`] to
//! the boot or the reload command, a running script's failure becomes a refusal.

use std::fmt;

/// A place in a script file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The path below the script folder, with `/`.
    pub file: String,
    /// The line, where it is known.
    pub line: Option<u32>,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}", self.file),
            None => f.write_str(&self.file),
        }
    }
}

/// What is wrong with the registrations of a script set, each list sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistrationProblems {
    /// Quests or events of the catalog that no file registers.
    pub missing: Vec<String>,
    /// Keys no quest and no event of the catalog has, each with its file.
    pub unknown: Vec<(String, String)>,
    /// Keys registered more than once, each with every file (twice when it stands there twice).
    pub duplicate: Vec<(String, Vec<String>)>,
}

impl RegistrationProblems {
    /// Whether nothing is wrong.
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.unknown.is_empty() && self.duplicate.is_empty()
    }
}

impl fmt::Display for RegistrationProblems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} missing, {} unknown, {} duplicate",
            self.missing.len(),
            self.unknown.len(),
            self.duplicate.len()
        )?;
        for key in &self.missing {
            write!(f, "\n  missing: {key}")?;
        }
        for (key, file) in &self.unknown {
            write!(f, "\n  unknown: {key} ({file})")?;
        }
        for (key, files) in &self.duplicate {
            write!(f, "\n  duplicate: {key} ({})", files.join(", "))?;
        }
        Ok(())
    }
}

/// Why a script set could not be loaded, or a script host not built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScriptError {
    /// The limits contradict each other.
    #[error("script limits: {0}")]
    Limits(&'static str),
    /// A file or folder cannot be read or has no place in the script folder.
    #[error("{file}: {reason}")]
    BadFile {
        /// The path below the script folder.
        file: String,
        /// What is wrong with it.
        reason: String,
    },
    /// The file is not valid Luau.
    #[error("{at}: {message}")]
    Compile {
        /// Where.
        at: Place,
        /// The compiler's message.
        message: String,
    },
    /// The file raised an error while it was loaded.
    #[error("{at}: {message}")]
    Runtime {
        /// Where.
        at: Place,
        /// The message.
        message: String,
    },
    /// The file ran too long while it was loaded.
    #[error("{at}: {message}")]
    Timeout {
        /// Where.
        at: Place,
        /// Which limit ended it.
        message: String,
    },
    /// The file needed too much memory while it was loaded.
    #[error("{at}: out of memory")]
    Memory {
        /// Where.
        at: Place,
    },
    /// A `needs` names an item or a quest that does not exist.
    #[error("{file}: needs of {key}: no such {what}")]
    Needs {
        /// The file.
        file: String,
        /// The quest whose `needs` it is.
        key: String,
        /// The item or quest.
        what: String,
    },
    /// Not every quest or event of the catalog is registered exactly once.
    #[error("registrations: {0}")]
    Registrations(RegistrationProblems),
    /// Two quests of the catalog have the same key.
    #[error("two quests have the key {0}")]
    AmbiguousKey(String),
    /// The VM itself could not be set up.
    #[error("the script host could not be built: {0}")]
    Host(String),
}

/// How a running script failed; the label `kind` of `ro_script_errors_total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    /// An error of the script or of the API.
    Runtime,
    /// The step limit: the script does too much.
    Timeout,
    /// The backstop of the clock: the machine stood still, or a library call was slow. A fault of the
    /// host rather than of the script.
    Stalled,
    /// The memory limit.
    Memory,
}

impl FailureKind {
    /// The metric label.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Timeout => "timeout",
            Self::Stalled => "stalled",
            Self::Memory => "memory",
        }
    }
}

/// The text of the error a callback raised, without the "runtime error: " that `mlua` prints before it.
fn bare_text(error: &mlua::Error) -> String {
    match error {
        mlua::Error::RuntimeError(text) => text.clone(),
        mlua::Error::CallbackError { cause, .. } => bare_text(cause),
        other => other.to_string(),
    }
}

/// The longest message kept of a script error, in characters: a script can raise any text.
const MESSAGE_CHARS: usize = 300;

/// A failed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// What ended it.
    pub(crate) kind: FailureKind,
    /// The line of `file`, where it is known.
    pub(crate) line: Option<u32>,
    /// One line of text.
    pub(crate) message: String,
}

impl Failure {
    /// Reads an error `mlua` returned while `file` ran.
    pub(crate) fn of(error: &mlua::Error, file: &str) -> Self {
        let kind = if is_memory(error) {
            FailureKind::Memory
        } else {
            FailureKind::Runtime
        };
        let (text, line) = match error {
            // Raised by an API function: the cause holds the message, the traceback the line.
            mlua::Error::CallbackError { traceback, cause } => {
                (bare_text(cause), line_in(traceback, file))
            }
            // Raised by Luau or `error()`: "file:line: message", then the traceback.
            mlua::Error::RuntimeError(text) => (text.clone(), line_in(text, file)),
            other => (other.to_string(), None),
        };
        let first = text.lines().next().unwrap_or_default();
        let bare = line
            .and_then(|line| first.strip_prefix(&format!("{file}:{line}: ")))
            .unwrap_or(first);
        Self {
            kind,
            line,
            message: bare.chars().take(MESSAGE_CHARS).collect(),
        }
    }

    /// The failure of a file that was being loaded.
    pub(crate) fn into_error(self, file: &str) -> ScriptError {
        let at = Place {
            file: file.to_owned(),
            line: self.line,
        };
        match self.kind {
            FailureKind::Runtime => ScriptError::Runtime {
                at,
                message: self.message,
            },
            FailureKind::Timeout | FailureKind::Stalled => ScriptError::Timeout {
                at,
                message: self.message,
            },
            FailureKind::Memory => ScriptError::Memory { at },
        }
    }
}

/// Whether the error is, or was caused by, the memory limit.
fn is_memory(error: &mlua::Error) -> bool {
    match error {
        mlua::Error::MemoryError(_) => true,
        mlua::Error::CallbackError { cause, .. } => is_memory(cause),
        _ => false,
    }
}

/// The first line number `text` gives for `file` (`file:12:`).
fn line_in(text: &str, file: &str) -> Option<u32> {
    let start = format!("{file}:");
    text.match_indices(&start).find_map(|(at, _)| {
        let rest = text.get(at + start.len()..)?;
        let digits = rest.split(':').next()?;
        digits.parse().ok()
    })
}

/// Reads a compile error (`12: Expected ...`, `mlua::Compiler::compile` leaves the chunk name out).
pub(crate) fn compile_error(error: &mlua::Error, file: &str) -> ScriptError {
    let text = match error {
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        other => other.to_string(),
    };
    let text = text.trim_start_matches(':');
    let (line, message) = match text.split_once(':') {
        Some((number, rest)) if number.parse::<u32>().is_ok() => (number.parse().ok(), rest),
        _ => (None, text),
    };
    ScriptError::Compile {
        at: Place {
            file: file.to_owned(),
            line,
        },
        message: message.trim().chars().take(MESSAGE_CHARS).collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_runtime_error_gives_its_line_and_its_bare_message() {
        let error = mlua::Error::RuntimeError(
            "special/a.luau:12: attempt to index nil\nstack traceback:\n\tspecial/a.luau:12: in x"
                .to_owned(),
        );
        assert_eq!(
            Failure::of(&error, "special/a.luau"),
            Failure {
                kind: FailureKind::Runtime,
                line: Some(12),
                message: "attempt to index nil".to_owned(),
            }
        );
    }

    #[test]
    fn an_api_error_takes_its_line_from_the_traceback() {
        let error = mlua::Error::CallbackError {
            traceback: "stack traceback:\n\ta.luau:3: in function 'accepted'\n\ta.luau:9: in b"
                .to_owned(),
            cause: Arc::new(mlua::Error::RuntimeError("too much".to_owned())),
        };
        let failure = Failure::of(&error, "a.luau");
        assert_eq!(
            (failure.line, failure.message.as_str()),
            (Some(3), "too much")
        );
    }

    #[test]
    fn a_memory_error_is_found_below_a_callback_error() {
        let error = mlua::Error::CallbackError {
            traceback: String::new(),
            cause: Arc::new(mlua::Error::MemoryError("not enough memory".to_owned())),
        };
        assert_eq!(Failure::of(&error, "a.luau").kind, FailureKind::Memory);
    }

    #[test]
    fn a_long_message_is_cut() {
        let error = mlua::Error::RuntimeError("x".repeat(5_000));
        assert_eq!(Failure::of(&error, "a.luau").message.len(), MESSAGE_CHARS);
    }

    #[test]
    fn a_compile_error_gives_its_line() {
        let error = mlua::Error::SyntaxError {
            message: "7: Expected 'end', got <eof>".to_owned(),
            incomplete_input: true,
        };
        assert_eq!(
            compile_error(&error, "a.luau"),
            ScriptError::Compile {
                at: Place {
                    file: "a.luau".to_owned(),
                    line: Some(7),
                },
                message: "Expected 'end', got <eof>".to_owned(),
            }
        );
    }
}
