//! The files for the writers of event scripts, made from the table of functions.

use std::fmt::Write as _;

use ro_game::event::script::EventHook;

use super::event_hook_name;
use super::functions::{EventFunction, EventReturns, event_functions};
use crate::api::docs::TYPE_HEAD;
use crate::api::{ParamKind, constants};

/// What a hook gets after `ev`, for the types: name and type.
const fn arguments(hook: EventHook) -> &'static str {
    match hook {
        EventHook::Started | EventHook::Decide => "",
        EventHook::Stage => ", number: number",
        EventHook::Timer => ", name: string",
        EventHook::PlayerEntered | EventHook::PlayerLeft => ", who: Who",
        EventHook::UnitKilled => ", unit: Unit, who: Who?",
        EventHook::Ended => {
            ", result: \"team_1\" | \"team_2\" | \"player\" | \"draw\" | \"nobody\""
        }
    }
}

/// The values of a hook, which no table row describes.
const VALUES: &str = "\
export type Who = {
\tteam: (self: Who) -> number?,
\tclass: (self: Who) -> number,
\tlevel: (self: Who) -> number,
\tnation: (self: Who) -> number,
}

export type Unit = {
\tid: (self: Unit) -> number,
\tis_boss: (self: Unit) -> boolean,
\tgroup: (self: Unit) -> string,
}

";

/// The text of `scripts/lua/types/event.d.luau`.
pub fn event_type_file() -> String {
    let mut text = TYPE_HEAD.to_owned();
    text.push_str(VALUES);
    text.push_str("export type Ev = {\n");
    for function in event_functions() {
        let mut params = String::from("self: Ev");
        for param in function.params {
            let kind = match param.kind {
                ParamKind::Whole { .. } => "number",
                ParamKind::Text { .. } => "string",
                ParamKind::Player => "Who",
            };
            let optional = if param.default.is_some() { "?" } else { "" };
            // Writing to a String cannot fail.
            let _ = write!(params, ", {}: {kind}{optional}", param.name);
        }
        if function.numbers > 0 {
            params.push_str(", ...number");
        }
        let _ = writeln!(
            text,
            "\t-- {} Hooks: {}.\n\t{}: ({params}) -> {},",
            function.about,
            hooks(function),
            function.name,
            match function.returns {
                EventReturns::Nothing => "()",
                EventReturns::Number => "number",
                EventReturns::MaybeNumber => "number?",
                EventReturns::Text => "string",
                EventReturns::Setting => "(number | string | boolean)?",
            },
        );
    }
    text.push_str(
        "}\n\nexport type EventDefinition = {\n\ttexts: { [string]: { [string]: string } }?,\n",
    );
    for hook in EventHook::ALL {
        let _ = writeln!(
            text,
            "\t{}: ((ev: Ev{}) -> ())?,",
            event_hook_name(hook),
            arguments(hook)
        );
    }
    text.push_str(
        "}\n\ndeclare event: {\n\tsimple: (code: string) -> (),\n\tdefine: (code: string, definition: EventDefinition) -> (),\n}\n",
    );
    for table in constants::tables() {
        let _ = writeln!(text, "\ndeclare {}: {{", table.name);
        for (name, value) in table.values {
            let _ = writeln!(text, "\t{name}: number, -- {value}");
        }
        text.push_str("}\n");
    }
    text
}

/// The text of `docs/tools/event-script-functions.md`.
pub fn event_function_page() -> String {
    let mut text = String::from(
        "\
# Event script functions

Generated from `crates/ro-script/src/event`: `cargo run -p ro-script --example script_api_files`. Do not edit. How event scripts work: `event-scripts.md`.

| Function | Gives back | Hooks | Arguments | What it does |
|---|---|---|---|---|
",
    );
    for function in event_functions() {
        let mut names: Vec<String> = Vec::new();
        let mut arguments: Vec<String> = Vec::new();
        for param in function.params {
            match param.default {
                Some(number) => {
                    names.push(format!("{}?", param.name));
                    arguments.push(format!(
                        "`{}`: {}, {number} when left out",
                        param.name,
                        param.kind.describe()
                    ));
                }
                None => {
                    names.push(param.name.to_owned());
                    arguments.push(format!("`{}`: {}", param.name, param.kind.describe()));
                }
            }
        }
        if function.numbers > 0 {
            names.push("...".to_owned());
            arguments.push(format!("then up to {} whole numbers", function.numbers));
        }
        let _ = writeln!(
            text,
            "| `ev:{}({})` | {} | {} | {} | {} |",
            function.name,
            names.join(", "),
            match function.returns {
                EventReturns::Nothing => "nothing (a request)",
                EventReturns::Number => "a number",
                EventReturns::MaybeNumber => "a number or nil",
                EventReturns::Text => "a text",
                EventReturns::Setting => "a number, a text, true, false or nil",
            },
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

fn hooks(function: &EventFunction) -> String {
    if function.hooks.len() == EventHook::ALL.len() {
        return "all".to_owned();
    }
    let names: Vec<&str> = function
        .hooks
        .iter()
        .copied()
        .map(event_hook_name)
        .collect();
    names.join(", ")
}
