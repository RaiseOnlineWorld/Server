//! The items the web shop sells, with what a player's use of each does: through a skill or outside the
//! magic engine (the assistant's hours, chests, coupons, services). An item without any use is listed
//! first: it would be sold for nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::model::{ItemLine, Matrix, State};

use super::cell;

pub(super) fn page(matrix: &Matrix) -> String {
    let mut out = String::from(
        "# What the items of the web shop do\n\n\
         Part of the [skill matrix](../skill-matrix.md). Every item of a product with its uses, as the functions \
         that carry them out answer (`ro_game::audit::item_uses`). The state is that of the use: a skill's own, \
         `implemented` for a use outside the magic engine, `none` for an item nothing uses. An item can still have \
         a purpose no use shows: a material, or the price of a service.\n\n",
    );
    let mut counts: BTreeMap<(State, String), usize> = BTreeMap::new();
    for item in &matrix.items {
        *counts
            .entry((item.state, item.uses.join(", ")))
            .or_default() += 1;
    }
    let short: Vec<&ItemLine> = matrix
        .items
        .iter()
        .filter(|i| i.state <= State::Stub)
        .collect();
    let on_sale = short.iter().filter(|i| i.on_sale).count();
    let _ = writeln!(
        out,
        "{} items; {} have no use or one that does nothing, {on_sale} of them on sale.\n",
        matrix.items.len(),
        short.len()
    );
    table(
        &mut out,
        "Without a use, or with one that does nothing",
        &short,
    );
    let rest: Vec<&ItemLine> = matrix
        .items
        .iter()
        .filter(|i| i.state > State::Stub && !i.only_worn)
        .collect();
    table(&mut out, "With a use", &rest);
    let worn = matrix.items.iter().filter(|i| i.only_worn).count();
    let _ = writeln!(out, "{worn} more items are only worn.");
    out
}

fn table(out: &mut String, title: &str, items: &[&ItemLine]) {
    let _ = writeln!(
        out,
        "## {title}\n\n| Item | Name | Products | Uses | State |\n| --- | --- | --- | --- | --- |"
    );
    for item in items {
        let _ = writeln!(
            out,
            "| {} | {} | {}{} | {} | {} |",
            item.id,
            cell(&item.name),
            item.products,
            if item.on_sale { "" } else { " (off sale)" },
            if item.uses.is_empty() {
                "**none found**".to_owned()
            } else {
                cell(&item.uses.join(", "))
            },
            item.state.as_str()
        );
    }
    out.push('\n');
}
