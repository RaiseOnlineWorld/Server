//! Extractor `ini_struct_list` (group 14f): the UE struct lines `+<key>=(...)` of one section of an ini
//! file (`data/levels/DefaultGame.ini`, `docs/data/tables/map_level_setting.md`).
//!
//! Parameters `section` and `key`. One row per line `+<key>=(Name=Value,...)` of `[<section>]`, in file
//! order. The fields of a struct are known from the SDK struct of the key (table [`STRUCTS`]); a field
//! that is not in it, a field given twice or missing, and a value that does not fit its type are errors.
//! Values: quoted strings, `True`/`False`, integers, and enum member names, which become the value of
//! the field's catalog enum. Every other line of the file is counted on the dropped list.

use std::collections::BTreeSet;

use super::catalog_enum::EnumCatalog;
use super::{ExtractContext, Extractor, ParamSpec, Place};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "ini_struct_list",
    params: &[
        ParamSpec {
            name: "section",
            required: true,
        },
        ParamSpec {
            name: "key",
            required: true,
        },
    ],
    run,
};

const INPUT: &str = "data/levels/DefaultGame.ini";

/// The type of a struct field.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Text,
    Bool,
    Integer,
    /// A member of this catalog enum, written without the enum prefix.
    Enum(&'static str),
}

/// The SDK structs of the keys this extractor reads: key, fields in SDK order.
const STRUCTS: &[(&str, &[(&str, Kind)])] = &[(
    // SDK `WorldGlobalSettings : TableRowBase`
    "WorldGlobalSettings",
    &[
        ("WordName", Kind::Text),
        ("isTownPlayer", Kind::Bool),
        ("isTeleportSkill", Kind::Bool),
        ("IsWeatherSetting", Kind::Bool),
        ("WeatherSezon", Kind::Integer),
        ("RandomWeatherSezon", Kind::Bool),
        ("StartRandomWeatherA", Kind::Bool),
        ("IsSkySetting", Kind::Bool),
        ("IsResetPosition", Kind::Bool),
        ("IsMountSkill", Kind::Bool),
        ("IsCDWMap", Kind::Bool),
        ("IsSkillLevelCheck", Kind::Bool),
        ("IsAlwaysSpawnTown", Kind::Bool),
        ("IsSnowWarSkill", Kind::Bool),
        ("IsRobaSkill", Kind::Bool),
        ("LevelGlobalType", Kind::Enum("ELevelGlobalType")),
    ],
)];

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let section = ctx.text_param("section")?;
    let key = ctx.text_param("key")?;
    let Some((_, fields)) = STRUCTS.iter().find(|(k, _)| *k == key) else {
        return Err(ctx.fail(format!("no SDK struct is known for the key `{key}`")));
    };
    let (file, text) = ctx.text(INPUT)?;
    let prefix = format!("+{key}=");
    let mut current: Option<&str> = None;
    let mut rows = 0_usize;
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        let place = Place {
            file: file.clone(),
            line: number + 1,
            path: None,
        };
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name);
            continue;
        }
        if line.trim().is_empty() || line.starts_with(';') {
            continue;
        }
        if current != Some(section.as_str()) {
            ctx.drop_text("other sections", "not the section of this mapping");
            continue;
        }
        let Some(body) = struct_line(line, &key).map_err(|msg| row_error(&place, msg))? else {
            ctx.drop_text(
                &format!("[{section}] other keys"),
                "another key of the section",
            );
            continue;
        };
        let row = parse_struct(body, fields).map_err(|msg| row_error(&place, msg))?;
        let named: Vec<(&str, Scalar)> = fields.iter().map(|(n, _)| *n).zip(row).collect();
        ctx.emit(place, named)?;
        rows += 1;
    }
    if rows == 0 {
        return Err(ctx.fail(format!("no line `{prefix}(...)` in section [{section}]")));
    }
    Ok(())
}

/// The struct text of a line `+<key>=(...)`; `None` for a line of another key. Any other operator on
/// the key (`.` add duplicate, `-` remove, `!` clear, or a plain assignment that replaces the list) is
/// an error: the rows would then depend on ini merge rules this extractor does not apply.
fn struct_line<'a>(line: &'a str, key: &str) -> Result<Option<&'a str>, String> {
    let (operator, rest) = match line.chars().next() {
        Some(op @ ('+' | '-' | '.' | '!')) => (Some(op), line.get(1..).unwrap_or("")),
        _ => (None, line),
    };
    let Some((name, body)) = rest.split_once('=') else {
        return Ok(None);
    };
    if name.trim() != key {
        return Ok(None);
    }
    match operator {
        Some('+') => Ok(Some(body)),
        Some(op) => Err(format!(
            "operator `{op}` on `{key}` is not supported (only `+{key}=`)"
        )),
        None => Err(format!(
            "`{key}=` replaces the list; only `+{key}=` lines are supported"
        )),
    }
}

fn row_error(place: &Place, msg: String) -> ImportError {
    ImportError::Row {
        file: place.file.to_string(),
        line: place.line,
        location: None,
        path: ".".to_owned(),
        msg,
    }
}

/// The values of `(Name=Value,...)` in the order of `fields`.
fn parse_struct(body: &str, fields: &[(&str, Kind)]) -> Result<Vec<Scalar>, String> {
    let inner = body
        .strip_prefix('(')
        .and_then(|b| b.strip_suffix(')'))
        .ok_or_else(|| format!("expected `(...)`, found `{body}`"))?;
    let mut values: Vec<Option<Scalar>> = vec![None; fields.len()];
    let mut seen = BTreeSet::new();
    for item in split_items(inner)? {
        let (name, raw) = item
            .split_once('=')
            .ok_or_else(|| format!("`{item}` is not Name=Value"))?;
        let Some(index) = fields.iter().position(|(n, _)| *n == name) else {
            return Err(format!("field `{name}` is not in the SDK struct"));
        };
        if !seen.insert(name) {
            return Err(format!("field `{name}` is given twice"));
        }
        let value = convert(raw, fields[index].1).map_err(|e| format!("field `{name}`: {e}"))?;
        if let Some(slot) = values.get_mut(index) {
            *slot = Some(value);
        }
    }
    values
        .into_iter()
        .zip(fields)
        .map(|(v, (name, _))| v.ok_or_else(|| format!("field `{name}` is missing")))
        .collect()
}

/// The `Name=Value` items, split at commas outside quotes.
fn split_items(inner: &str) -> Result<Vec<&str>, String> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' | ')' if !quoted => return Err("nested structs are not supported".to_owned()),
            ',' if !quoted => {
                items.push(inner.get(start..i).unwrap_or(""));
                start = i + 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err("a quoted string is not closed".to_owned());
    }
    items.push(inner.get(start..).unwrap_or(""));
    Ok(items)
}

fn convert(raw: &str, kind: Kind) -> Result<Scalar, String> {
    match kind {
        Kind::Text => {
            let inner = raw
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
                .ok_or_else(|| format!("expected a quoted string, found `{raw}`"))?;
            if inner.contains(['"', '\\']) {
                return Err(format!("escapes in `{raw}` are not supported"));
            }
            Ok(Scalar::Text(inner.to_owned()))
        }
        Kind::Bool => match raw {
            "True" => Ok(Scalar::Bool(true)),
            "False" => Ok(Scalar::Bool(false)),
            _ => Err(format!("expected True or False, found `{raw}`")),
        },
        Kind::Integer => raw
            .parse::<i64>()
            .map(Scalar::integer)
            .map_err(|_| format!("expected an integer, found `{raw}`")),
        Kind::Enum(name) => {
            if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return Err(format!("expected a member name of {name}, found `{raw}`"));
            }
            EnumCatalog::get()?
                .value(name, &format!("{name}::{raw}"))
                .map(Scalar::integer)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use super::*;

    const FIELDS: &[(&str, Kind)] = &[
        ("Name", Kind::Text),
        ("On", Kind::Bool),
        ("Count", Kind::Integer),
        ("Type", Kind::Enum("ELevelGlobalType")),
    ];

    #[test]
    fn a_struct_line_gives_its_values_in_field_order() {
        let row = parse_struct(
            "(On=True,Name=\"L_A, b\",Type=CastleDefenseWarLevel,Count=-3)",
            FIELDS,
        )
        .unwrap();
        assert_eq!(
            row,
            [
                Scalar::Text("L_A, b".to_owned()),
                Scalar::Bool(true),
                Scalar::integer(-3),
                Scalar::integer(4)
            ]
        );
    }

    #[test]
    fn only_the_add_operator_is_accepted_on_the_mapped_key() {
        assert_eq!(struct_line("+K=(A=1)", "K"), Ok(Some("(A=1)")));
        assert_eq!(struct_line("+Other=(A=1)", "K"), Ok(None));
        assert_eq!(struct_line("UIRegistry=/Game/X", "K"), Ok(None));
        for (line, expected) in [
            (".K=(A=1)", "operator `.`"),
            ("-K=(A=1)", "operator `-`"),
            ("!K=ClearArray", "operator `!`"),
            ("K=(A=1)", "replaces the list"),
        ] {
            let error = struct_line(line, "K").unwrap_err();
            assert!(error.contains(expected), "{line}: {error}");
        }
    }

    #[test]
    fn unknown_missing_doubled_and_malformed_fields_are_errors() {
        for (body, expected) in [
            (
                "(Name=\"a\",On=True,Count=1,Type=DefaultLevel,X=1)",
                "not in the SDK struct",
            ),
            ("(Name=\"a\",On=True,Count=1)", "`Type` is missing"),
            (
                "(Name=\"a\",On=True,On=False,Count=1,Type=DefaultLevel)",
                "twice",
            ),
            (
                "(Name=\"a\",On=yes,Count=1,Type=DefaultLevel)",
                "True or False",
            ),
            (
                "(Name=\"a\",On=True,Count=1.5,Type=DefaultLevel)",
                "integer",
            ),
            (
                "(Name=\"a\",On=True,Count=1,Type=NoSuchLevel)",
                "NoSuchLevel",
            ),
            ("(Name=a,On=True,Count=1,Type=DefaultLevel)", "quoted"),
            ("(Name=\"a,On=True)", "not closed"),
            ("Name=\"a\"", "expected `(...)`"),
            ("(Name=\"a\",On=(True),Count=1,Type=DefaultLevel)", "nested"),
        ] {
            let error = parse_struct(body, FIELDS).unwrap_err();
            assert!(error.contains(expected), "{body}: {error}");
        }
    }
}
