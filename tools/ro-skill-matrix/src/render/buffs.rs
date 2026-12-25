//! The view by buff type: which skills give it, what it changes on a player and on a monster, how long
//! it runs, what refuses, replaces and ends it, and what the client is told.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ro_content::{Content, MagicEffect, MagicId, MagicType4};
use ro_game::audit::{BuffAudit, BuffHolder, Support, buff};
use ro_game::buff::BuffType;
use ro_game::buff::saved::item_buff;
use ro_game::magic::cast::is_offensive;

use crate::model::{Matrix, Row, State, buff_type};
use crate::settings::Settings;

use super::cell;

const RULES: &str = "# Buffs and debuffs by type\n\n\
View of the [skill matrix](../skill-matrix.md) by `BuffType` (`content.magic_type_4.buff_type`), whoever casts it. \
The values come from the functions that apply a buff (`ro_game::audit::buff`). A type that only shows its icon is a stub.\n\n\
The rules that hold for every type (`crates/ro-game/src/buff`, `instance/buffs.rs`):\n\n\
- One entry per type and unit. A **buff** of a type already there is refused before anything is paid; a **debuff** \
replaces the old one. A speed-up is also refused while a slow runs.\n\
- It ends when its time is over, at death, and when a cure removes it (only what an enemy or a monster cast). The \
player can cancel its own buffs, no debuff, and no speed-up while slowed or stunned. **Moving and being hit end \
no buff**; they end invisibility (type 9) and a monster's sleep (type 7), which are no `BuffType`.\n\
- A relog, a zone change and a channel change keep only buffs from items, with their time left; all others end.\n\
- The player hears s2c 0x23 with the type and the time (icon and clock) and s2c 0x11 at the end. Everybody who sees \
the unit hears the s2c 0x23, also who comes later; nobody else hears the end.\n\n\
| Type | What | Skills | On a player | On a monster | Time | A second one | A cure | Kept at relog | Client record | State | Source |\n\
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n";

/// The skills and the answers of one type.
#[derive(Default)]
struct Type<'a> {
    rows: Vec<&'a Row>,
    named: BTreeSet<String>,
    player: BTreeSet<String>,
    monster: BTreeSet<String>,
    built_on_player: bool,
    built_on_monster: bool,
    seconds: BTreeSet<u32>,
    debuff: BTreeSet<bool>,
    cured: BTreeSet<bool>,
    kept: BTreeSet<bool>,
    unread: BTreeMap<&'static str, usize>,
}

/// The most different values a cell names.
const MOST: usize = 6;

pub(super) fn page(matrix: &Matrix, settings: &Settings, content: &Content) -> String {
    let mut types: BTreeMap<i32, Type<'_>> = BTreeMap::new();
    for row in &matrix.rows {
        let id = MagicId(row.id);
        let Some(def) = content.magic.get(id) else {
            continue;
        };
        let named = [&def.first, &def.second].into_iter().find_map(|r| match r {
            Some(MagicEffect::Buff(row)) => Some(row),
            _ => None,
        });
        let Some(effect) = named.or_else(|| content.magic.type4_row_of(id)) else {
            continue;
        };
        let entry = types.entry(effect.buff_type).or_default();
        entry.rows.push(row);
        entry.named.insert(row.text.name.clone());
        entry.seconds.insert(effect.duration_seconds);
        entry.cured.insert(is_offensive(def.base.target));
        entry
            .kept
            .insert(item_buff(&def.base) && !BuffType(effect.buff_type).is_lock());
        add(entry, effect);
    }
    let mut out = String::from(RULES);
    for (kind, entry) in &types {
        line(&mut out, settings, *kind, entry);
    }
    out.push_str(
        "\n## Columns with a value that nothing reads\n\n\
         A row can hold a value in a column its type does not use. Whether the official server reads it is open.\n\n\
         | Type | Column | Skills |\n| --- | --- | --- |\n",
    );
    for (kind, entry) in &types {
        for (column, count) in &entry.unread {
            let _ = writeln!(out, "| {kind} | `{column}` | {count} |");
        }
    }
    out
}

fn add(entry: &mut Type<'_>, effect: &MagicType4) {
    let player = buff(effect, BuffHolder::Player);
    let monster = buff(effect, BuffHolder::Monster);
    entry.built_on_player |= player.support == Support::Built;
    entry.built_on_monster |= monster.support == Support::Built;
    entry.debuff.insert(player.is_debuff);
    for (column, _) in &player.unread {
        *entry.unread.entry(*column).or_default() += 1;
    }
    entry.player.extend(changes(&player));
    entry.monster.extend(changes(&monster));
}

fn changes(audit: &BuffAudit) -> Vec<String> {
    if audit.locks {
        return vec!["cannot act or move".to_owned()];
    }
    audit
        .changes
        .iter()
        .map(|c| format!("{} {:+}", c.name, c.by))
        .chain(audit.acts.map(str::to_owned))
        .collect()
}

fn line(out: &mut String, settings: &Settings, kind: i32, entry: &Type<'_>) {
    let keys = [
        format!("buff-{kind}"),
        format!("unnamed-buff-{kind}"),
        if kind == BuffType::STUN.0 {
            "hidden-stun".to_owned()
        } else {
            String::new()
        },
    ];
    let known = keys.iter().find_map(|k| settings.kinds.kinds.get(k));
    let seconds: Vec<u32> = entry.seconds.iter().copied().collect();
    let time = match (seconds.first(), seconds.last()) {
        (Some(low), Some(high)) if low != high => format!("{low} to {high} s"),
        (Some(low), _) => format!("{low} s"),
        _ => String::new(),
    };
    let _ = writeln!(
        out,
        "| {kind} | {} | {}: {} | {} | {} | {time} | {} | {} | {} | {} | {} | {} |",
        cell(known.map_or("", |k| k.what.as_str())),
        entry.rows.len(),
        cell(&some(&entry.named)),
        values(&entry.player),
        values(&entry.monster),
        both(&entry.debuff, "replaces", "refused"),
        both(&entry.cured, "removes it", "leaves it"),
        both(&entry.kept, "yes", "no"),
        if BuffType(kind).wire().is_some() {
            "icon and time, observers too"
        } else {
            "none"
        },
        state(entry, kind),
        known.map_or("", |k| k.source.as_str()),
    );
}

/// The state of the type: of its skills that carry it, the lowest that any caster reaches.
fn state(entry: &Type<'_>, kind: i32) -> &'static str {
    let carried = entry
        .rows
        .iter()
        .filter(|r| r.audit.is_cast())
        .flat_map(|r| r.audit.parts.iter().map(move |p| (r, p)))
        .filter(|(_, p)| buff_type(p.kind) == Some(kind))
        .collect::<Vec<_>>();
    if carried.is_empty() {
        return State::None.as_str();
    }
    if !entry.built_on_player || carried.iter().any(|(_, p)| p.support != Support::Built) {
        return State::Stub.as_str();
    }
    let untested = carried
        .iter()
        .any(|(r, p)| r.untested.contains(&p.kind.to_string()));
    if untested {
        State::Implemented.as_str()
    } else if carried.iter().all(|(r, _)| r.state == State::Verified) {
        State::Verified.as_str()
    } else {
        State::Tested.as_str()
    }
}

fn some(names: &BTreeSet<String>) -> String {
    let more = names.len().saturating_sub(MOST);
    let mut text = names
        .iter()
        .take(MOST)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if more > 0 {
        let _ = write!(text, " and {more} more");
    }
    text
}

fn values(changes: &BTreeSet<String>) -> String {
    if changes.is_empty() {
        "**nothing**".to_owned()
    } else {
        cell(&some(changes))
    }
}

fn both(answers: &BTreeSet<bool>, yes: &str, no: &str) -> String {
    match (answers.contains(&true), answers.contains(&false)) {
        (true, true) => format!("{yes} or {no}, by skill"),
        (true, false) => yes.to_owned(),
        _ => no.to_owned(),
    }
}
