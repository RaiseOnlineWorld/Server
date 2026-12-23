//! One thing that changed, how dangerous it is and what in our server it touches.

use std::collections::BTreeSet;

/// How much a change hurts while nobody has dealt with it. The order is the order of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Danger {
    /// The new client cannot play on the server, or the import of the new data stops.
    Breaks,
    /// Everything runs, but the game shows or does something else than the official one.
    PlaysWrong,
    /// New, and nothing of ours knows it: a person has to find out what it is.
    Unknown,
    /// Texts, pictures and things our server does not use.
    Harmless,
}

impl Danger {
    /// Every danger, worst first.
    pub const ALL: [Self; 4] = [
        Self::Breaks,
        Self::PlaysWrong,
        Self::Unknown,
        Self::Harmless,
    ];

    /// The heading in the report.
    pub fn title(self) -> &'static str {
        match self {
            Self::Breaks => "Breaks the game or the import",
            Self::PlaysWrong => "The game runs, but plays wrong",
            Self::Unknown => "New and unknown: find out what it is",
            Self::Harmless => "Harmless: texts, looks, things we do not use",
        }
    }
}

/// What part of the game a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// Messages between client and server, and the values they are built from.
    Messages,
    /// Lists of named numbers.
    Enums,
    /// Tables and columns of the client's data.
    Tables,
    /// Items, sets, upgrades, runes.
    Items,
    /// Skills and their effects.
    Skills,
    /// Monsters, NPCs and what they drop.
    Monsters,
    /// Quests.
    Quests,
    /// Shops, exchanges, premium.
    Shops,
    /// Gathering, crafting, fishing.
    Professions,
    /// Levels, gates, spawns, map points.
    Maps,
    /// Experience, class values, titles, events, mounts and other rules.
    Rules,
    /// Anything else, under its own name.
    Other,
}

impl Area {
    /// The word in front of a finding.
    pub fn title(self) -> &'static str {
        match self {
            Self::Messages => "Messages",
            Self::Enums => "Enums",
            Self::Tables => "Client tables",
            Self::Items => "Items",
            Self::Skills => "Skills",
            Self::Monsters => "Monsters",
            Self::Quests => "Quests",
            Self::Shops => "Shops",
            Self::Professions => "Professions",
            Self::Maps => "Maps",
            Self::Rules => "Game rules",
            Self::Other => "Other data",
        }
    }
}

/// The places of our server a finding touches, as paths from the repository root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touches {
    /// Records of the protocol catalog.
    pub catalog: BTreeSet<String>,
    /// Mapping files of the import, with the table they fill.
    pub mappings: BTreeSet<String>,
    /// Migrations that name the table.
    pub migrations: BTreeSet<String>,
    /// Code and scripts that name it.
    pub code: BTreeSet<String>,
}

impl Touches {
    /// Whether nothing of ours is touched.
    pub fn is_empty(&self) -> bool {
        self.catalog.is_empty()
            && self.mappings.is_empty()
            && self.migrations.is_empty()
            && self.code.is_empty()
    }
}

/// One thing that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// How dangerous it is.
    pub danger: Danger,
    /// The danger instead, when something of ours names one of `words`.
    pub if_used: Option<Danger>,
    /// What it is about.
    pub area: Area,
    /// What happened, in one sentence.
    pub title: String,
    /// What follows from it and what to do.
    pub advice: String,
    /// The changed values and rows, one line each.
    pub details: Vec<String>,
    /// The names to look up in the repository: `content.item_base`, `ClientSayParams`.
    pub words: BTreeSet<String>,
    /// What it touches.
    pub touches: Touches,
}

impl Finding {
    /// A finding without details.
    pub fn new(danger: Danger, area: Area, title: String, advice: &str) -> Self {
        Self {
            danger,
            if_used: None,
            area,
            title,
            advice: advice.to_owned(),
            details: Vec::new(),
            words: BTreeSet::new(),
            touches: Touches::default(),
        }
    }
}

/// `1 row`, `2 rows`.
pub(crate) fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}
