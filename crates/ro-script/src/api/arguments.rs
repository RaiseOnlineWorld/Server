//! The arguments of an API function: their description and the one check of what a script passed.

use mlua::{LuaString, MultiValue, Value};

use super::{ApiError, ApiFunction};

/// The kind and range of an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// A whole number in this range, ends included.
    Whole {
        /// The smallest.
        from: i64,
        /// The largest.
        to: i64,
    },
    /// Valid UTF-8 of 1 to `most` characters without control characters.
    Text {
        /// The most characters.
        most: usize,
    },
}

impl ParamKind {
    /// What the argument must be, for messages and documentation.
    pub(super) fn describe(self) -> String {
        match self {
            Self::Whole { from, to } => format!("a whole number from {from} to {to}"),
            Self::Text { most } => format!("a text of 1 to {most} characters"),
        }
    }
}

/// One argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    /// Its name.
    pub name: &'static str,
    /// Its kind.
    pub kind: ParamKind,
    /// The number used when it is left out; `None` when it must be given.
    pub default: Option<i64>,
}

/// A checked argument.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Arg {
    Whole(i64),
    Text(String),
}

/// The checked arguments of one call, in the order of [`ApiFunction::params`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Args(Vec<Arg>);

impl Args {
    /// Checks what a script passed to `function`, called as a method.
    pub(super) fn read(function: &ApiFunction, values: &MultiValue) -> Result<Self, ApiError> {
        let mut values = values.iter();
        if !matches!(values.next(), Some(Value::Table(_))) {
            return Err(ApiError::NoSelf {
                function: function.name,
            });
        }
        if values.len() > function.params.len() {
            return Err(ApiError::TooManyArguments {
                function: function.name,
                most: function.params.len(),
            });
        }
        let mut args = Vec::with_capacity(function.params.len());
        for param in function.params {
            let arg = check(param, values.next()).ok_or_else(|| ApiError::BadArgument {
                function: function.name,
                argument: param.name,
                expected: param.kind.describe(),
            })?;
            args.push(arg);
        }
        Ok(Self(args))
    }

    /// The whole number at `place`. 0 only when a row of the table declares its arguments wrongly; the
    /// tests call every function.
    pub(super) fn whole(&self, place: usize) -> i64 {
        match self.0.get(place) {
            Some(Arg::Whole(number)) => *number,
            _ => 0,
        }
    }

    /// The text at `place`, under the same condition as [`Self::whole`].
    pub(super) fn text(&self, place: usize) -> &str {
        match self.0.get(place) {
            Some(Arg::Text(text)) => text,
            _ => "",
        }
    }
}

fn check(param: &Param, value: Option<&Value>) -> Option<Arg> {
    match (param.kind, value) {
        (_, None | Some(Value::Nil)) => param.default.map(Arg::Whole),
        // A number without a fraction arrives as `Integer` (Luau numbers are doubles).
        (ParamKind::Whole { from, to }, Some(Value::Integer(number))) => {
            (from..=to).contains(number).then_some(Arg::Whole(*number))
        }
        (ParamKind::Text { most }, Some(Value::String(text))) => text_of(text, most).map(Arg::Text),
        _ => None,
    }
}

/// The text, when it is valid UTF-8 of 1 to `most` characters without control characters.
pub(super) fn text_of(text: &LuaString, most: usize) -> Option<String> {
    // Counting the characters of a very long text would be the slow part; its bytes are known.
    if text.as_bytes().len() > most.saturating_mul(char::MAX.len_utf8()) {
        return None;
    }
    let text = text.to_str().ok()?;
    let characters = text.chars().count();
    let fits = (1..=most).contains(&characters) && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}
