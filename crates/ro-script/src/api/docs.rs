//! The files for script writers, made from the table of functions.

use std::fmt::Write as _;

use ro_game::quest::script::QuestHook;

use super::{ApiFunction, ApiTable, ParamKind, Returns, constants, functions, hook_name};

/// The first lines of the type files.
pub(crate) const TYPE_HEAD: &str = "\
-- Types of the script API for the editor (luau-lsp). Generated from crates/ro-script/src/api:
-- cargo run -p ro-script --example script_api_files
-- The server never loads this file.

";

/// The types around the functions, which no table row describes.
const QUEST_TYPES: &str = "\
export type QuestNeeds = {
\titems: { number }?,
\tquests: { string }?,
}

export type QuestDefinition = {
\tneeds: QuestNeeds?,
";

/// The table `quest`.
const QUEST_TABLE: &str = "\
}

declare quest: {
\tsimple: (key: string) -> (),
\tdefine: (key: string, definition: QuestDefinition) -> (),
}
";

/// The text of `scripts/lua/types/quest.d.luau`.
pub fn type_file() -> String {
    let mut text = TYPE_HEAD.to_owned();
    text.push_str("export type Ctx = {\n");
    for function in functions() {
        let mut params = String::from("self: Ctx");
        for param in function.params {
            let kind = match param.kind {
                ParamKind::Whole { .. } => "number",
                ParamKind::Text { .. } => "string",
                // No quest function takes one.
                ParamKind::Player => "Who",
            };
            let optional = if param.default.is_some() { "?" } else { "" };
            // Writing to a String cannot fail.
            let _ = write!(params, ", {}: {kind}{optional}", param.name);
        }
        let _ = writeln!(
            text,
            "\t-- {} Hooks: {}.\n\t{}: ({params}) -> {},",
            function.about,
            hooks(function),
            function.name,
            luau_type(function.returns),
        );
    }
    text.push_str("}\n\n");
    text.push_str(QUEST_TYPES);
    for hook in QuestHook::ALL {
        let _ = writeln!(text, "\t{}: ((ctx: Ctx) -> ())?,", hook_name(hook));
    }
    text.push_str(QUEST_TABLE);
    for table in constants::tables() {
        let _ = writeln!(text, "\ndeclare {}: {{", table.name);
        for (name, value) in table.values {
            let _ = writeln!(text, "\t{name}: number, -- {value}");
        }
        text.push_str("}\n");
    }
    text
}

/// The text of `docs/tools/script-functions.md`.
pub fn function_page() -> String {
    let mut text = String::from(
        "\
# Script functions

Generated from `crates/ro-script/src/api`: `cargo run -p ro-script --example script_api_files`. Do not edit. How scripts work: `scripts.md`.

| Function | Gives back | Hooks | Arguments | What it does |
|---|---|---|---|---|
",
    );
    for function in functions() {
        let names: Vec<String> = function
            .params
            .iter()
            .map(|param| match param.default {
                Some(_) => format!("{}?", param.name),
                None => param.name.to_owned(),
            })
            .collect();
        let arguments: Vec<String> = function
            .params
            .iter()
            .map(|param| match param.default {
                Some(number) => format!(
                    "`{}`: {}, {number} when left out",
                    param.name,
                    param.kind.describe()
                ),
                None => format!("`{}`: {}", param.name, param.kind.describe()),
            })
            .collect();
        let table = match function.table {
            ApiTable::Ctx => "ctx",
        };
        let _ = writeln!(
            text,
            "| `{table}:{}({})` | {} | {} | {} | {} |",
            function.name,
            names.join(", "),
            result(function.returns),
            hooks(function),
            if arguments.is_empty() {
                "–".to_owned()
            } else {
                arguments.join("; ")
            },
            function.about,
        );
    }
    text
}

fn hooks(function: &ApiFunction) -> String {
    if function.hooks.len() == QuestHook::ALL.len() {
        return "all".to_owned();
    }
    let names: Vec<&str> = function.hooks.iter().copied().map(hook_name).collect();
    names.join(", ")
}

fn luau_type(returns: Returns) -> String {
    match returns {
        Returns::Nothing => "()".to_owned(),
        Returns::Boolean => "boolean".to_owned(),
        Returns::Number => "number".to_owned(),
        Returns::OneOf(texts) => quoted(texts, " | "),
    }
}

fn result(returns: Returns) -> String {
    match returns {
        Returns::Nothing => "nothing (a request)".to_owned(),
        Returns::Boolean => "true or false".to_owned(),
        Returns::Number => "a number".to_owned(),
        Returns::OneOf(texts) => quoted(texts, ", "),
    }
}

fn quoted(texts: &[&str], between: &str) -> String {
    let texts: Vec<String> = texts.iter().map(|text| format!("\"{text}\"")).collect();
    texts.join(between)
}
