//! The arguments of an API function: their description and the one check of what a script passed.

use mlua::{LuaString, MultiValue, Value};

use ro_game::event::script::ScriptPlayer;

use super::ApiError;
use crate::event::Who;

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
    /// A player an event hook was given.
    Player,
}

impl ParamKind {
    /// What the argument must be, for messages and documentation.
    pub(crate) fn describe(self) -> String {
        match self {
            Self::Whole { from, to } => format!("a whole number from {from} to {to}"),
            Self::Text { most } => format!("a text of 1 to {most} characters"),
            Self::Player => "a player this hook was given".to_owned(),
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
    Player(ScriptPlayer),
}

/// The checked arguments of one call, in the order of the function's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Args(Vec<Arg>);

impl Args {
    /// Checks what a script passed to `function` of `table`, called as a method. After its `params` it takes
    /// up to `further` whole numbers.
    pub(crate) fn read(
        (table, function): (&'static str, &'static str),
        params: &[Param],
        further: usize,
        values: &MultiValue,
    ) -> Result<Self, ApiError> {
        let mut values = values.iter();
        if !matches!(values.next(), Some(Value::Table(_))) {
            return Err(ApiError::NoSelf { table, function });
        }
        let most = params.len().saturating_add(further);
        if values.len() > most {
            return Err(ApiError::TooManyArguments { function, most });
        }
        let mut args = Vec::with_capacity(most);
        for param in params {
            let arg = check(param, values.next()).ok_or_else(|| ApiError::BadArgument {
                function,
                argument: param.name,
                expected: param.kind.describe(),
            })?;
            args.push(arg);
        }
        for value in values {
            let Value::Integer(number) = value else {
                return Err(ApiError::BadArgument {
                    function,
                    argument: "number",
                    expected: "a whole number".to_owned(),
                });
            };
            args.push(Arg::Whole(*number));
        }
        Ok(Self(args))
    }

    /// The whole numbers from `place` on.
    pub(crate) fn numbers_from(&self, place: usize) -> Vec<i64> {
        self.0
            .iter()
            .skip(place)
            .filter_map(|arg| match arg {
                Arg::Whole(number) => Some(*number),
                Arg::Text(_) | Arg::Player(_) => None,
            })
            .collect()
    }

    /// The player at `place`; `None` under the same condition as [`Self::whole`].
    pub(crate) fn player(&self, place: usize) -> Option<ScriptPlayer> {
        match self.0.get(place) {
            Some(Arg::Player(player)) => Some(*player),
            _ => None,
        }
    }

    /// The whole number at `place`. 0 only when a row of the table declares its arguments wrongly; the
    /// tests call every function.
    pub(crate) fn whole(&self, place: usize) -> i64 {
        match self.0.get(place) {
            Some(Arg::Whole(number)) => *number,
            _ => 0,
        }
    }

    /// The text at `place`, under the same condition as [`Self::whole`].
    pub(crate) fn text(&self, place: usize) -> &str {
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
        (ParamKind::Player, Some(Value::UserData(value))) => {
            value.borrow::<Who>().ok().map(|who| Arg::Player(who.0))
        }
        _ => None,
    }
}

/// The text, when it is valid UTF-8 of 1 to `most` characters without control characters.
pub(crate) fn text_of(text: &LuaString, most: usize) -> Option<String> {
    // Counting the characters of a very long text would be the slow part; its bytes are known.
    if text.as_bytes().len() > most.saturating_mul(char::MAX.len_utf8()) {
        return None;
    }
    let text = text.to_str().ok()?;
    let characters = text.chars().count();
    let fits = (1..=most).contains(&characters) && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}
