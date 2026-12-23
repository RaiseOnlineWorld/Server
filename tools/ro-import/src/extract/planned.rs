//! Extractors the approved mappings name before their group has written them (`_format.md` section 4).

/// Name of an extractor and the Task 14 group(s) whose implementation step writes it.
///
/// Only `ro-import check-mappings` accepts these ([`super::ExtractorRegistry::with_planned`]): a source
/// block that names one is reported as planned, with any scalar parameters, instead of failing. An
/// import never does: there an unregistered extractor is still an error. A registered extractor of the
/// same name always wins, so an entry may stay here after its group has registered it.
pub const PLANNED_EXTRACTORS: &[(&str, &str)] = &[
    ("class_start", "14a"),
    ("quest_asset", "14d"),
    ("title_bonus_effect", "14e"),
    ("monster_info", "14f"),
    ("level_actor", "14f, 14i"),
    ("worldmap_maps", "14f"),
    ("worldmap_pois", "14f"),
    ("ini_struct_list", "14f"),
    ("pak_datatable", "14g"),
    ("pak_data_asset", "14i"),
];
