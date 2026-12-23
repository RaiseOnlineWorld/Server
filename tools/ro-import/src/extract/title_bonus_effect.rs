//! Extractor `title_bonus_effect` (group 14e, `docs/data/tables/specific_title_bonus_effect.md` 2c):
//! the JSON list in the column `bonus` of `dump_ram_SPESIFIC_TITLE_BONUS.jsonl`, one output row per
//! single bonus.
//!
//! `bonus` is a JSON document written as a string. It is parsed with the same reader as the line, so a
//! repeated key or a value of the wrong type is a row error; its location is
//! `<line>:$.bonus.titleBonuses[<index>]`. The other columns of the line are imported by
//! `content.specific_title_bonus` and are on the dropped list.

use std::sync::Arc;

use super::{ExtractContext, Extractor, Node, Place};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(crate) const EXTRACTOR: Extractor = Extractor {
    name: "title_bonus_effect",
    params: &[],
    run,
};

/// Columns of the line that `content.specific_title_bonus` imports from the same file.
const IMPORTED_ELSEWHERE: [&str; 5] = ["title", "rank_idx", "rank_type", "description", "status"];
const IMPORTED_ELSEWHERE_REASON: &str =
    "imported by content.specific_title_bonus from the same file";

/// The keys of the `bonus` document and of one of its elements.
const LIST_KEY: &str = "titleBonuses";
const ELEMENT_KEYS: [&str; 3] = ["tag", "value", "isPercent"];

/// One output row without the title's `Id`, and where it comes from.
type BonusRow = (Place, Vec<(&'static str, Scalar)>);

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let files = ctx.files();
    let [file] = files.as_slice() else {
        return Err(ctx.fail(format!(
            "needs exactly one input file (dump_ram_SPESIFIC_TITLE_BONUS.jsonl), got {}",
            files.len()
        )));
    };
    for key in IMPORTED_ELSEWHERE {
        ctx.drop_path(key, IMPORTED_ELSEWHERE_REASON);
    }
    ctx.for_each_line(file, &mut |ctx, line| {
        let id = integer(line.field("Id")?)?;
        for (place, fields) in bonus_rows(line)? {
            let mut row = vec![("Id", id.clone())];
            row.extend(fields);
            ctx.emit(place, row)?;
        }
        Ok(())
    })
}

/// The rows of the `bonus` list of one line, in list order.
fn bonus_rows(line: &Node) -> Result<Vec<BonusRow>, ImportError> {
    let bonus = line.field("bonus")?;
    let Scalar::Text(text) = bonus.scalar()? else {
        return Err(bonus.error("`bonus` must be a string that holds a JSON document"));
    };
    let place = line.place();
    let document = Node::root(&place.file, place.line, text.as_bytes()).map_err(|e| match e {
        ImportError::Row { msg, .. } => bonus.error(format!("`bonus` is not valid JSON: {msg}")),
        other => other,
    })?;
    rows_of(&document, &place.file, place.line).map_err(inside_bonus)
}

fn rows_of(document: &Node, file: &Arc<str>, line: usize) -> Result<Vec<BonusRow>, ImportError> {
    exact_keys(document, &[LIST_KEY])?;
    let mut rows = Vec::new();
    for (index, element) in document.field(LIST_KEY)?.items()?.iter().enumerate() {
        exact_keys(element, &ELEMENT_KEYS)?;
        let place = Place {
            file: Arc::clone(file),
            line,
            path: Some(format!("$.bonus.{LIST_KEY}[{index}]")),
        };
        rows.push((
            place,
            vec![
                ("tag", integer(element.field("tag")?)?),
                ("value", integer(element.field("value")?)?),
                ("isPercent", boolean(element.field("isPercent")?)?),
            ],
        ));
    }
    Ok(rows)
}

/// A row error inside the `bonus` document names its place below `$.bonus`.
fn inside_bonus(error: ImportError) -> ImportError {
    match error {
        ImportError::Row {
            file,
            line,
            location: Some(location),
            path,
            msg,
        } => ImportError::Row {
            file,
            line,
            location: Some(location.replacen('$', "$.bonus", 1)),
            path,
            msg,
        },
        other => other,
    }
}

/// Fails unless the object has exactly the keys `expected` (in any order).
fn exact_keys(node: &Node, expected: &[&str]) -> Result<(), ImportError> {
    let found: Vec<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    let missing: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|k| !found.contains(k))
        .collect();
    let unknown: Vec<&str> = found
        .iter()
        .copied()
        .filter(|k| !expected.contains(k))
        .collect();
    if missing.is_empty() && unknown.is_empty() {
        return Ok(());
    }
    Err(node.error(format!(
        "expected exactly the keys {expected:?}; missing {missing:?}, unknown {unknown:?}"
    )))
}

/// A JSON integer (no fraction, no exponent).
fn integer(node: &Node) -> Result<Scalar, ImportError> {
    let scalar = node.scalar()?;
    let is_integer = matches!(&scalar, Scalar::Number(text)
        if text.strip_prefix('-').unwrap_or(text).bytes().all(|b| b.is_ascii_digit()));
    if is_integer {
        Ok(scalar)
    } else {
        Err(node.error("expected a JSON integer"))
    }
}

/// A JSON boolean.
fn boolean(node: &Node) -> Result<Scalar, ImportError> {
    match node.scalar()? {
        scalar @ Scalar::Bool(_) => Ok(scalar),
        _ => Err(node.error("expected a JSON boolean")),
    }
}
