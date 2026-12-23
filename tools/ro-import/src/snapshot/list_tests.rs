//! Unit tests of the fixed list against the real mapping files and between the origins.

use std::collections::BTreeSet;
use std::path::Path;

use ro_util::ClientBuild;

use super::*;
use crate::extract::ExtractorRegistry;
use crate::mapping::load_mappings;
use crate::paths::matches_pattern;

/// Every `file` pattern of every source block of `docs/data/mapping/*.toml`.
fn mapping_patterns() -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping");
    let registry = ExtractorRegistry::builtin().with_planned();
    let mappings = load_mappings(&dir, &registry).unwrap();
    mappings
        .iter()
        .flat_map(|m| m.sources.iter().flat_map(|s| s.files.iter().cloned()))
        .collect()
}

/// The table entries of `ramtables` in the list, as the tool names the files; not the client's schema,
/// which no mapping reads.
fn ram_sources() -> BTreeSet<&'static str> {
    LISTED
        .iter()
        .filter(|l| l.origin == RAMTABLES_ORIGIN && l.source != SCHEMA_SOURCE)
        .map(|l| l.source)
        .collect()
}

#[test]
fn the_ramtables_list_is_exactly_what_the_mappings_read() {
    let patterns = mapping_patterns();
    let listed = ram_sources();
    // vacuum guard: the item, magic, economy and profession tables
    assert!(patterns.len() > 40 && listed.len() > 20, "{patterns:?}");

    let used: BTreeSet<&str> = patterns
        .iter()
        .filter_map(|p| p.strip_prefix(RAMTABLES_PREFIX))
        .collect();
    let unlisted: Vec<&&str> = used.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "mappings read RAM tables the list does not take: {unlisted:?}"
    );
    let unused: Vec<&&str> = listed.difference(&used).collect();
    assert!(
        unused.is_empty(),
        "listed RAM tables no mapping reads: {unused:?}"
    );
}

/// K265: the `gamedb` entries are the `game_db_` files the mappings read, no more and no less, and none of
/// them is a table the list takes from RAM as well (a table both hold is compared, not copied twice).
#[test]
fn the_gamedb_list_is_exactly_what_the_mappings_read() {
    let used: BTreeSet<String> = mapping_patterns()
        .iter()
        .filter(|p| p.starts_with(GAMEDB_PREFIX))
        .cloned()
        .collect();
    let listed: BTreeSet<String> = targets(GAMEDB_ORIGIN).into_iter().collect();
    // vacuum guard: the table of K265 (1); ZONE_BONUS stays off (K265 (2))
    assert_eq!(
        listed,
        BTreeSet::from(["game_db_GATHERING_TOOLBONUS.jsonl".to_owned()])
    );
    assert_eq!(used, listed);
    let ram = ram_sources();
    for l in LISTED.iter().filter(|l| l.origin == GAMEDB_ORIGIN) {
        assert!(
            !ram.contains(l.source),
            "{} is taken from RAM too",
            l.source
        );
    }
}

/// The snapshot path of every entry of one origin.
fn targets(origin: &str) -> Vec<String> {
    LISTED
        .iter()
        .filter(|l| l.origin == origin)
        .map(|l| {
            let name = l.source.rsplit_once('/').map_or(l.source, |(_, n)| n);
            format!("{}{}{name}", l.target_dir, l.target_prefix)
        })
        .collect()
}

/// G-K36-04, G-K36-05: a snapshot of a new build must not need the prototype, whose files nothing reads
/// again from a new client. So no file comes from it, and no mapping reads one of its old names.
#[test]
fn every_file_is_made_by_a_tool_of_this_repository() {
    for listed in LISTED {
        assert!(
            [GAMEDB_ORIGIN, RAMTABLES_ORIGIN, UEXPORT_ORIGIN].contains(&listed.origin),
            "{}",
            listed.source
        );
    }
    // vacuum guard: both lists are real, and the schema is on the list
    assert!(targets(UEXPORT_ORIGIN).len() >= 8 && ram_sources().len() >= 37);
    assert!(targets(RAMTABLES_ORIGIN).contains(&SCHEMA_TARGET.to_owned()));
    let provided: Vec<String> = [UEXPORT_ORIGIN, RAMTABLES_ORIGIN, GAMEDB_ORIGIN]
        .into_iter()
        .flat_map(targets)
        .collect();
    for pattern in mapping_patterns() {
        assert!(
            provided.iter().any(|path| matches_pattern(&pattern, path)),
            "a mapping reads `{pattern}`, which the list does not take"
        );
    }
}

/// The `uexport` list is the files the mappings read from the exporter, no more and no less: every
/// listed file is read by a mapping, and every mapping pattern is provided by one origin.
#[test]
fn the_uexport_list_is_exactly_what_the_mappings_read() {
    let patterns = mapping_patterns();
    let exported = targets(UEXPORT_ORIGIN);
    assert!(patterns.len() > 40, "{patterns:?}");

    let unused: Vec<&String> = exported
        .iter()
        .filter(|path| !patterns.iter().any(|p| matches_pattern(p, path)))
        .collect();
    assert!(
        unused.is_empty(),
        "listed uexport files no mapping reads: {unused:?}"
    );

    // a pattern of the exporter's directories (`data/<dir>/`) must be listed for uexport
    let unlisted: Vec<&String> = patterns
        .iter()
        .filter(|p| p.starts_with("data/") && (p.contains("pak_") || p.starts_with("data/levels/")))
        .filter(|p| !exported.iter().any(|e| matches_pattern(p, e)))
        .collect();
    assert!(
        unlisted.is_empty(),
        "mappings read pak or level files `uexport` does not list: {unlisted:?}"
    );
}

/// `UEXPORT_PLANNED` is the part of the `uexport` list a manifest of an older list lacks.
#[test]
fn the_planned_uexport_files_are_all_listed() {
    let exported = targets(UEXPORT_ORIGIN);
    for planned in UEXPORT_PLANNED {
        assert!(exported.iter().any(|e| e == planned), "{planned}");
    }
}

#[test]
fn the_default_uexport_directory_is_below_tmp() {
    let build = ClientBuild::new("2026-12-04").unwrap();
    assert_eq!(
        default_uexport_dir(&build),
        Path::new("tmp").join("uexport").join("2026-12-04")
    );
}
