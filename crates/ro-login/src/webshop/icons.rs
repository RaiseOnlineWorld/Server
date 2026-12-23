//! The page's icons: simple line drawings of our own, one SVG sprite in the page. The official shop
//! loads an icon font from another host, which our page never does.

use std::fmt::Write as _;

/// Name and drawing (24 by 24, drawn with lines).
const ICONS: [(&str, &str); 22] = [
    ("home", "M4 11 12 4l8 7v9h-5v-6H9v6H4z"),
    (
        "fire",
        "M12 3c1 4 6 6 6 11a6 6 0 0 1-12 0c0-3 2-4 3-7 1 1 2 2 2 4 1-2 1-5 1-8z",
    ),
    (
        "shirt",
        "M8 4 3 7l2 5 2-1v9h10v-9l2 1 2-5-5-3a4 4 0 0 1-8 0z",
    ),
    (
        "paw",
        "M12 12c-3 0-5 3-5 5s2 3 5 2c3 1 5 0 5-2s-2-5-5-5zM6 8v2M10 5v2M14 5v2M18 8v2",
    ),
    (
        "compass",
        "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM15 9l-2 4-4 2 2-4z",
    ),
    (
        "sparkle",
        "M10 5l1.5 4.5L16 11l-4.5 1.5L10 17l-1.5-4.5L4 11l4.5-1.5zM18 4v4M16 6h4M18 16v4M16 18h4",
    ),
    (
        "trophy",
        "M8 4h8v6a4 4 0 0 1-8 0zM8 6H4c0 3 1 5 4 5M16 6h4c0 3-1 5-4 5M12 14v4M8 20h8",
    ),
    ("store", "M4 9l1-5h14l1 5zM5 9v11h14V9M9 20v-6h6v6"),
    (
        "gift",
        "M4 9h16v4H4zM6 13v7h12v-7M12 9v11M12 9C8 9 7 4 10 4c2 0 2 5 2 5s0-5 2-5c3 0 2 5-2 5z",
    ),
    (
        "percent",
        "M6 18 18 6M7 5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM17 15a2 2 0 1 0 0 4 2 2 0 0 0 0-4z",
    ),
    ("inbox", "M4 5h16v14H4zM4 14h5a3 3 0 0 0 6 0h5"),
    ("bag", "M5 8h14l1 12H4zM9 8V7a3 3 0 0 1 6 0v1"),
    ("cart", "M3 4h3l2 11h10l2-8H7M9 18v2M17 18v2"),
    ("crown", "M4 18h16l1-10-5 4-4-7-4 7-5-4z"),
    (
        "language",
        "M4 6h9M8 4v2M6 6c0 4 3 7 6 8M11 6c0 4-3 7-7 8M12 20l4-10 4 10M13.5 17h5",
    ),
    ("search", "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5"),
    ("bin", "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"),
    ("minus", "M5 12h14"),
    ("plus", "M5 12h14M12 5v14"),
    ("check", "M5 12l5 5 9-10"),
    (
        "heart",
        "M12 20C5 15 3 12 3 9a4.5 4.5 0 0 1 9-1.5 4.5 4.5 0 0 1 9 1.5c0 3-2 6-9 11z",
    ),
    ("close", "M6 6l12 12M18 6 6 18"),
];

/// The sprite, once in the page.
pub(super) fn sprite() -> String {
    let mut out = String::from(r#"<svg width="0" height="0" style="position:absolute">"#);
    for (name, path) in ICONS {
        let _ = write!(
            out,
            r#"<symbol id="i-{name}" viewBox="0 0 24 24"><path d="{path}"/></symbol>"#
        );
    }
    out.push_str("</svg>");
    out
}

/// The icon `name` in the element the official styles size and colour.
pub(super) fn icon(name: &str) -> String {
    format!(r##"<i class="ico"><svg><use href="#i-{name}"/></svg></i>"##)
}

#[cfg(test)]
pub(super) fn has(name: &str) -> bool {
    ICONS.iter().any(|(known, _)| *known == name)
}
