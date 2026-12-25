//! The rows of the matrix: a skill with its users, the engine's answer, the claims of its text and its
//! state.

use std::collections::{BTreeMap, BTreeSet};

use ro_codegen::matrix::TestEvidence;
use ro_content::{Content, MagicDef, MagicEffect, MagicId};
use ro_game::audit::{
    Caster, ItemUse, PartKind, SkillAudit, SkillsOfItems, Support, audit, facts, item_uses,
    meets_monsters, monster_skills, required_level,
};
use ro_util::{ItemId, NpcId};

use crate::MatrixError;
use crate::claims::{Claim, Subject, Verdict, check};
use crate::settings::{Finding, ObservedUser, Reviews, Settings};
use crate::source::{Source, Text};

/// The start of a coverage marker of a test: `// covers-skill: heal buff-40`.
pub const MARKER: &str = "covers-skill:";

/// A skill number XOR this is the plain number `magic_type_18.action_id` uses (`magic.md` 4.1).
const PLAIN_NUMBER_KEY: i32 = 30_249_183;

/// How far a skill is, in this order (K224).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// The cast is refused, nobody ever casts it, or no code exists.
    None,
    /// Accepted, but a part of it does nothing.
    Stub,
    /// Every part does what the row says.
    Implemented,
    /// Implemented, and a registered test covers every kind of part it has.
    Tested,
    /// Tested, and compared with the text and the official source, with the evidence named.
    Verified,
}

impl State {
    /// Every state, in order.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Stub,
        Self::Implemented,
        Self::Tested,
        Self::Verified,
    ];

    /// The name in the matrix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Stub => "stub",
            Self::Implemented => "implemented",
            Self::Tested => "tested",
            Self::Verified => "verified",
        }
    }
}

/// Who uses a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// A class skill of players.
    Class,
    /// An item, a mount, a pet or a worn set.
    Item,
    /// A monster.
    Monster,
    /// Nobody that the data names, or only the actor another skill places.
    Nobody,
}

impl Group {
    /// Every group, in order.
    pub const ALL: [Self; 4] = [Self::Class, Self::Item, Self::Monster, Self::Nobody];

    /// The name in the matrix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Class => "class skills",
            Self::Item => "item skills",
            Self::Monster => "monster skills",
            Self::Nobody => "no user found",
        }
    }
}

/// One skill.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its number.
    pub id: i32,
    /// Its name and text.
    pub text: Text,
    /// Who uses it.
    pub group: Group,
    /// The package that checks it (Task 38b) and the page that shows it.
    pub package: &'static str,
    /// The class byte (`101` … `212`), 0 for none.
    pub class: u8,
    /// The skill points it needs.
    pub points: i32,
    /// The level it needs.
    pub level: i32,
    /// A player can get it today.
    pub obtainable: bool,
    /// Its users, in words.
    pub users: Vec<String>,
    /// The open zones a monster that names it stands in, by their place in `open_zones`.
    pub open_zone: Option<usize>,
    /// What the engine does with it.
    pub audit: SkillAudit,
    /// What its text says.
    pub claims: Vec<Claim>,
    /// How far it is.
    pub state: State,
    /// The kinds of its parts that no test covers.
    pub untested: Vec<String>,
    /// When the user played it.
    pub played: Option<String>,
    /// Who verified it and how, and whether on the client that counts today.
    pub verified: Option<Mark>,
    /// What the check of its text found.
    pub check: Option<Checked>,
}

/// A mark of a person that names the client version it was made on (K254).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The words.
    pub text: String,
    /// The client version.
    pub client: String,
    /// It is the version that counts today; else the skill is to be checked again.
    pub is_current: bool,
}

/// The check of a skill against its text (Task 38b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// What it found.
    pub finding: Finding,
    /// What exactly, and where.
    pub mark: Mark,
    /// When and how the finding was repaired.
    pub fixed: Option<String>,
}

impl Row {
    /// Whether its text differs from the engine: what a person found counts before the automatic
    /// comparison, which cannot read every text.
    pub fn differs(&self) -> bool {
        match &self.check {
            Some(check) => check.finding == Finding::TextAgainstData,
            None => self.claims.iter().any(|c| c.verdict == Verdict::Differs),
        }
    }

    /// The finding of a check that nobody has repaired.
    pub fn open_finding(&self) -> Option<&Checked> {
        self.check
            .as_ref()
            .filter(|c| c.finding.is_open() && c.fixed.is_none())
    }

    /// Whether the skill is to be checked again: never checked or verified on the client that counts
    /// today, or repaired since (K254).
    pub fn is_to_check_again(&self) -> bool {
        let verified = self.verified.as_ref().is_some_and(|v| v.is_current);
        let checked = self
            .check
            .as_ref()
            .is_some_and(|c| c.mark.is_current && c.fixed.is_none());
        !verified && !checked
    }

    /// The kinds that are not built, by id.
    pub fn open_kinds(&self) -> BTreeSet<String> {
        self.audit
            .parts
            .iter()
            .filter(|p| p.support != Support::Built)
            .map(|p| p.kind.to_string())
            .collect()
    }

    /// The class line: 1 warrior, 2 rogue, 3 mage, 4 priest.
    pub fn line(&self) -> Option<&'static str> {
        line_of(self.class)
    }
}

/// The class line of a class byte.
pub fn line_of(class: u8) -> Option<&'static str> {
    match class % 100 {
        1 | 5 | 6 => Some("warrior"),
        2 | 7 | 8 => Some("rogue"),
        3 | 9 | 10 => Some("mage"),
        4 | 11 | 12 => Some("priest"),
        _ => None,
    }
}

/// The matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    /// Every skill, by number.
    pub rows: Vec<Row>,
    /// The items of the web shop with their uses, by number.
    pub items: Vec<ItemLine>,
    /// The kinds of effects with what `kinds.toml` says of them and the tests that cover them.
    pub tests: BTreeMap<String, Vec<String>>,
}

/// Every package, in the order of the overview, with the title of its page.
pub const PACKAGES: [(&str, &str); 13] = [
    ("warrior", "Warrior, Warlord"),
    ("rogue", "Rogue, Bounty Hunter"),
    (
        "mage-1",
        "Magician, Archmage: the free skills and the first two trees",
    ),
    (
        "mage-2",
        "Magician, Archmage: the third tree and the master skills",
    ),
    (
        "priest-1",
        "Priest, Paladin: the free skills, the first tree and the master skills",
    ),
    ("priest-2", "Priest, Paladin: the second and third tree"),
    (
        "items-restore",
        "Items: potions, food and what else changes HP and MP",
    ),
    (
        "items-boosts",
        "Items: food and scrolls that give a combat or movement buff, set procs",
    ),
    (
        "items-professions",
        "Items: food and scrolls for professions, experience and gold",
    ),
    (
        "items-other",
        "Items: mounts, pets, emotes, warps, stealth, cures",
    ),
    ("monsters-open", "Monsters of the open zones"),
    ("monsters-closed", "Monsters of the zones that are not open"),
    (
        "without-user",
        "Skills nobody uses, and skills of placed actors",
    ),
];

/// The first of Rise's own profession buff types, and the last (`magic_type_4.md` 4.2).
const PROFESSION_BUFFS: std::ops::RangeInclusive<i32> = 182..=213;
/// The experience and gold buff types.
const REWARD_BUFFS: [i32; 4] = [11, 16, 55, 225];

fn package(def: &MagicDef, group: Group, open_zone: Option<usize>) -> &'static str {
    let category = def.base.skill_page_id % 10;
    match group {
        Group::Class => match def.base.class.map(u8::from).and_then(line_of) {
            Some("warrior") => "warrior",
            Some("rogue") => "rogue",
            Some("mage") if matches!(category, 0 | 5 | 6) => "mage-1",
            Some("mage") => "mage-2",
            _ if matches!(category, 0 | 5 | 8) => "priest-1",
            _ => "priest-2",
        },
        Group::Monster if open_zone.is_some() => "monsters-open",
        Group::Monster => "monsters-closed",
        Group::Nobody => "without-user",
        Group::Item => match &def.first {
            Some(MagicEffect::Vital(_)) => "items-restore",
            Some(MagicEffect::Buff(row))
                if PROFESSION_BUFFS.contains(&row.buff_type) && row.buff_type != 210
                    || REWARD_BUFFS.contains(&row.buff_type) =>
            {
                "items-professions"
            }
            Some(MagicEffect::Buff(_)) => "items-boosts",
            _ => "items-other",
        },
    }
}

/// What the rows are built from.
pub struct Inputs<'a> {
    /// The loaded content.
    pub content: &'a Content,
    /// The names and users.
    pub source: &'a Source,
    /// The committed files.
    pub settings: &'a Settings,
    /// The markers of the registered tests.
    pub evidence: &'a TestEvidence,
}

impl Matrix {
    /// Builds the matrix.
    ///
    /// # Errors
    /// [`MatrixError::Problems`] with every problem at once: a skill without a text, a kind without an
    /// entry in `kinds.toml` or an entry without a kind, a marker that names no kind or stands above no
    /// test, a review of an unknown skill, a verified skill that is not tested or whose text differs.
    pub fn build(inputs: &Inputs<'_>) -> Result<Self, MatrixError> {
        let users = Users::new(inputs);
        let mut problems: Vec<String> = Vec::new();
        let mut rows = Vec::with_capacity(inputs.content.magic.len());
        for def in inputs.content.magic.defs() {
            let id = def.base.magic_id.0;
            let Some(text) = inputs.source.texts.get(&id) else {
                problems.push(format!("skill {id} has no text"));
                continue;
            };
            rows.push(row(inputs, &users, def, text));
        }
        let packages: BTreeMap<i32, &'static str> =
            rows.iter().map(|r| (r.id, r.package)).collect();
        problems.extend(inputs.settings.problems(&packages));
        let kinds: BTreeSet<String> = rows
            .iter()
            .flat_map(|r| r.audit.parts.iter().map(|p| p.kind.to_string()))
            .collect();
        let known = &inputs.settings.kinds.kinds;
        problems.extend(
            kinds
                .iter()
                .filter(|k| !known.contains_key(*k))
                .map(|k| format!("kinds.toml: the kind `{k}` has no entry")),
        );
        let refusals = &inputs.settings.kinds.refusals;
        let unexplained: BTreeSet<&str> = rows
            .iter()
            .filter(|r| r.open_kinds().is_empty())
            .filter_map(|r| r.audit.refusal)
            .filter(|why| !refusals.contains_key(*why))
            .collect();
        problems.extend(unexplained.into_iter().map(|why| {
            format!("kinds.toml: the refusal `{why}` has no entry and no kind explains it")
        }));
        problems.extend(
            refusals
                .keys()
                .filter(|why| !rows.iter().any(|r| r.audit.refusal == Some(why.as_str())))
                .map(|why| format!("kinds.toml: no skill is refused for `{why}`")),
        );
        problems.extend(
            known
                .keys()
                .filter(|k| !kinds.contains(*k))
                .map(|k| format!("kinds.toml: no skill has the kind `{k}`")),
        );
        problems.extend(
            inputs
                .evidence
                .markers
                .iter()
                .filter(|m| !kinds.contains(&m.id))
                .map(|m| format!("{}: the marker names no kind: `{}`", m.at, m.id)),
        );
        problems.extend(inputs.evidence.misplaced.iter().cloned());
        problems.extend(rows.iter().filter_map(verified_too_early));
        if !problems.is_empty() {
            return Err(MatrixError::Problems(problems));
        }
        let tests = kinds
            .into_iter()
            .map(|kind| {
                let by = inputs.evidence.binaries_of(&kind);
                let by = by.into_iter().map(str::to_owned).collect();
                (kind, by)
            })
            .collect();
        let items = shop_items(inputs, &rows);
        Ok(Self { rows, items, tests })
    }
}

/// An item the web shop sells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLine {
    /// The item.
    pub id: i32,
    /// Its name.
    pub name: String,
    /// The products that hold it.
    pub products: String,
    /// One of them is on sale.
    pub on_sale: bool,
    /// What a use of it does, in words.
    pub uses: Vec<String>,
    /// It is worn and nothing else.
    pub only_worn: bool,
    /// How far its best use is.
    pub state: State,
}

fn shop_items(inputs: &Inputs<'_>, rows: &[Row]) -> Vec<ItemLine> {
    let skills = SkillsOfItems::new(inputs.content);
    let states: BTreeMap<i32, (State, &str)> = rows
        .iter()
        .map(|r| (r.id, (r.state, r.text.name.as_str())))
        .collect();
    let mut out = Vec::new();
    for (item, sources) in &inputs.source.item_sources {
        let products: Vec<i32> = sources.iter().filter_map(|s| s.product).collect();
        let Some(def) = inputs.content.items.get(ItemId(*item)) else {
            continue;
        };
        if products.is_empty() {
            continue;
        }
        let uses = item_uses(inputs.content, &skills, def);
        let mut state = State::None;
        let mut words = Vec::new();
        for use_ in &uses {
            let (reached, word) = match use_ {
                ItemUse::Skill(id) | ItemUse::Animal(id) => {
                    let (state, name) = states.get(&id.0).copied().unwrap_or((State::None, ""));
                    (
                        state,
                        format!("{} {} {name} ({})", use_.as_str(), id.0, state.as_str()),
                    )
                }
                ItemUse::AssistantTime(seconds) => (
                    State::Implemented,
                    format!("{} {} h", use_.as_str(), seconds / SECONDS_PER_HOUR),
                ),
                other => (State::Implemented, other.as_str().to_owned()),
            };
            state = state.max(reached);
            words.push(word);
        }
        out.push(ItemLine {
            id: *item,
            name: def.item.name.trim().to_owned(),
            products: numbers(&products),
            on_sale: sources.iter().any(|s| s.on_sale),
            only_worn: uses == [ItemUse::Worn],
            uses: words,
            state,
        });
    }
    out
}

/// Seconds of an hour.
const SECONDS_PER_HOUR: i64 = 3_600;

/// A verified mark on a skill that cannot be verified yet.
fn verified_too_early(row: &Row) -> Option<String> {
    let is_current = row.verified.as_ref().is_some_and(|v| v.is_current);
    (is_current && row.state != State::Verified).then(|| {
        format!(
            "skill {} is marked verified, but it is {}{}",
            row.id,
            row.state.as_str(),
            if row.differs() {
                " and its text differs from the engine"
            } else if row.open_finding().is_some() {
                " or a check found something open"
            } else {
                ""
            }
        )
    })
}

fn row(inputs: &Inputs<'_>, users: &Users, def: &MagicDef, text: &Text) -> Row {
    let id = def.base.magic_id.0;
    let used = users.of(inputs, def);
    let package = package(def, used.group, used.open_zone);
    let mut audit = audit(inputs.content, def, used.caster);
    if audit.refusal.is_none() {
        audit.refusal = used.never;
    }
    let numbers = facts(inputs.content, def);
    let claims = check(
        &text.description,
        &Subject {
            facts: &numbers,
            audit: &audit,
            meets_monsters: used.caster != Caster::Monster && meets_monsters(def),
        },
    );
    let reviews = inputs.settings.reviews.get(package);
    let client = &inputs.settings.kinds.client;
    let verified = reviews.and_then(|r| {
        // One of the client that counts today before an older one.
        let mut marks: Vec<Mark> = r
            .verified
            .iter()
            .filter(|v| v.ids.contains(&id))
            .map(|v| Mark {
                text: format!("{} by {}: {}", v.date, v.by, v.evidence),
                client: v.client.clone(),
                is_current: v.client == *client,
            })
            .collect();
        marks.sort_by_key(|m| !m.is_current);
        marks.into_iter().next()
    });
    let check = reviews.and_then(|r| checked(r, id, client));
    let played = reviews.and_then(|r| {
        r.played
            .iter()
            .find(|p| p.ids.contains(&id))
            .map(|p| p.date.clone())
    });
    let untested: BTreeSet<String> = audit
        .parts
        .iter()
        .map(|p| p.kind.to_string())
        .filter(|kind| inputs.evidence.binaries_of(kind).is_empty())
        .collect();
    let mut row = Row {
        id,
        text: text.clone(),
        group: used.group,
        package,
        class: def.base.class.map_or(0, u8::from),
        points: def.base.required_skill_points,
        level: if def.base.class.is_some() {
            required_level(def)
        } else {
            0
        },
        obtainable: used.obtainable,
        users: used.words,
        open_zone: used.open_zone,
        audit,
        claims,
        state: State::None,
        untested: untested.into_iter().collect(),
        played,
        verified,
        check,
    };
    let is_verified = row.verified.as_ref().is_some_and(|v| v.is_current)
        && !row.differs()
        && row.open_finding().is_none();
    row.state = state(&row.audit, row.untested.is_empty(), is_verified);
    row
}

/// The latest check of `id` in `reviews`, with its repair.
fn checked(reviews: &Reviews, id: i32, client: &str) -> Option<Checked> {
    let check = reviews
        .check
        .iter()
        .filter(|c| c.ids.contains(&id))
        .max_by(|a, b| a.date.cmp(&b.date))?;
    let place = if check.place.is_empty() {
        String::new()
    } else {
        format!(" [{}]", check.place)
    };
    let fixed = reviews
        .fixed
        .iter()
        .filter(|f| f.ids.contains(&id) && f.date >= check.date)
        .max_by(|a, b| a.date.cmp(&b.date))
        .map(|f| format!("{}: {}", f.date, f.evidence));
    Some(Checked {
        finding: check.finding,
        mark: Mark {
            text: format!("{}{place}", check.what),
            client: check.client.clone(),
            is_current: check.client == client,
        },
        fixed,
    })
}

fn state(audit: &SkillAudit, tested: bool, verified: bool) -> State {
    if !audit.is_cast() {
        State::None
    } else if !audit.is_whole() {
        State::Stub
    } else if !tested {
        State::Implemented
    } else if !verified {
        State::Tested
    } else {
        State::Verified
    }
}

/// Who uses one skill.
struct Used {
    group: Group,
    caster: Caster,
    /// Why it is never cast although a cast would pass.
    never: Option<&'static str>,
    obtainable: bool,
    words: Vec<String>,
    open_zone: Option<usize>,
}

/// The users of every skill.
struct Users {
    /// The items whose `effect1` is the skill, by skill.
    effect_items: BTreeMap<i32, Vec<ItemId>>,
    /// The skills whose placed actor casts it, by skill.
    placed_by: BTreeMap<i32, Vec<i32>>,
    /// The monsters whose stat row lets the AI cast it, by skill.
    cast_by: BTreeMap<MagicId, Vec<i32>>,
    /// The skills a fired trigger casts, by skill.
    fired_by: BTreeMap<i32, Vec<i32>>,
}

impl Users {
    fn new(inputs: &Inputs<'_>) -> Self {
        let mut effect_items: BTreeMap<i32, Vec<ItemId>> = BTreeMap::new();
        for (item, _, magic) in &inputs.source.effect_items {
            effect_items.entry(*magic).or_default().push(ItemId(*item));
        }
        let mut placed_by: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        let mut fired_by: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        for def in inputs.content.magic.defs() {
            let id = def.base.magic_id;
            for row in [&def.first, &def.second].into_iter().flatten() {
                if let MagicEffect::Actor(row) = row
                    && row.action_type == ro_game::magic::type18::ACTION_PLACED_ACTOR
                {
                    let cast = row.action_id ^ PLAIN_NUMBER_KEY;
                    if inputs.content.magic.contains(cast) {
                        placed_by.entry(cast).or_default().push(id.0);
                    }
                }
            }
            let trigger = ro_content::MagicTriggerId(id.0);
            if let Some(fired) = inputs
                .content
                .magic_triggers
                .get(trigger)
                .and_then(|t| t.executed_magic)
            {
                fired_by.entry(fired.0).or_default().push(id.0);
            }
        }
        let mut cast_by: BTreeMap<MagicId, Vec<i32>> = BTreeMap::new();
        for npc in inputs.source.npc_names.keys() {
            for magic in monster_skills(inputs.content, NpcId(*npc)) {
                cast_by.entry(magic).or_default().push(*npc);
            }
        }
        Self {
            effect_items,
            placed_by,
            cast_by,
            fired_by,
        }
    }

    fn of(&self, inputs: &Inputs<'_>, def: &MagicDef) -> Used {
        let id = def.base.magic_id.0;
        let source = inputs.source;
        let mut words = Vec::new();
        if let Some(fired) = self.fired_by.get(&id) {
            words.push(format!("fired by the trigger of {}", numbers(fired)));
        }
        if def.base.needs_unlock && !source.quests.contains(&id) {
            words.push(NO_SKILL_QUEST.to_owned());
        }
        // The procs of the sets stand on class pages too, but in no tree: the set is their user.
        let learned = source.tree.contains(&id) || source.quests.contains(&id);
        if def.base.class.is_some() && (learned || !source.sets.contains_key(&id)) {
            return class_user(source, id, words);
        }
        let casters = self.cast_by.get(&def.base.magic_id);
        let turns = source.turns.get(&id);
        let seen: Vec<&ObservedUser> = inputs
            .settings
            .observed
            .iter()
            .filter(|o| o.skill == id)
            .collect();
        if turns.is_some() || casters.is_some() || !seen.is_empty() {
            let turns = turns.map(Vec::as_slice).unwrap_or_default();
            return monster_user(inputs, turns, casters, &seen, words);
        }
        let mut items: BTreeSet<ItemId> = self
            .effect_items
            .get(&id)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        // The item a class skill uses up is its price, not its user.
        items.extend(
            def.base
                .required_item
                .filter(|_| def.base.class.is_none())
                .filter(|item| inputs.content.items.get(*item).is_some()),
        );
        let sets = source.sets.get(&id);
        let events = source.events.get(&id);
        if !items.is_empty() || sets.is_some() || events.is_some() {
            let (mut described, obtainable) = item_words(inputs, &items);
            words.append(&mut described);
            for (when, set) in sets.into_iter().flatten().take(MOST_NAMES) {
                words.push(format!("set {} ({when})", set_name(set)));
            }
            if let Some(more) = sets.and_then(|s| s.len().checked_sub(MOST_NAMES))
                && more > 0
            {
                words.push(format!("{more} more sets"));
            }
            for event in events.into_iter().flatten() {
                words.push(format!("event {event}"));
            }
            return Used {
                group: Group::Item,
                caster: if items.is_empty() && events.is_none() {
                    Caster::SetProc
                } else {
                    Caster::Player
                },
                never: None,
                obtainable: obtainable || sets.is_some(),
                words,
                open_zone: None,
            };
        }
        let placed = self.placed_by.get(&id);
        if let Some(by) = placed {
            words.push(format!("the actor that {} places", numbers(by)));
        }
        Used {
            group: Group::Nobody,
            caster: Caster::Player,
            never: Some(if placed.is_some() {
                "placed_actor_not_built"
            } else {
                "nobody_casts_it"
            }),
            obtainable: false,
            words,
            open_zone: None,
        }
    }
}

/// The most items, monsters or sets a row names; the rest are counted.
const MOST_NAMES: usize = 6;

/// The words of a skill that a skill quest unlocks (K224, Phase 5 Task 16): its cast needs the unlock.
const NEEDS_SKILL_QUEST: &str = "needs its skill quest";
/// The words of a skill that `TargetAction` 1 closes but no skill quest unlocks (K224): as a player's own
/// skill nothing opens it; a trigger, a set, an item or a monster that casts it decides on its own (K221).
const NO_SKILL_QUEST: &str =
    "TargetAction 1 without a skill quest: closed as a player's own skill (K221)";

fn numbers(ids: &[i32]) -> String {
    let texts: Vec<String> = ids.iter().take(MOST_NAMES).map(i32::to_string).collect();
    let more = ids.len().saturating_sub(MOST_NAMES);
    if more == 0 {
        texts.join(", ")
    } else {
        format!("{} and {more} more", texts.join(", "))
    }
}

/// The set's name without its slot list (`Acc_PlusBlue_|Ring|Neck|` is `Acc_PlusBlue`).
fn set_name(name: &str) -> &str {
    name.split('|').next().unwrap_or(name).trim_end_matches('_')
}

fn class_user(source: &Source, id: i32, mut words: Vec<String>) -> Used {
    let in_tree = source.tree.contains(&id);
    let quest = source.quests.contains(&id);
    if in_tree {
        words.push("class tree".to_owned());
    }
    if quest {
        words.push(NEEDS_SKILL_QUEST.to_owned());
    }
    if !in_tree && !quest {
        words.push("no source found".to_owned());
    }
    Used {
        group: Group::Class,
        caster: Caster::Player,
        never: None,
        obtainable: in_tree || quest,
        words,
        open_zone: None,
    }
}

fn item_words(inputs: &Inputs<'_>, items: &BTreeSet<ItemId>) -> (Vec<String>, bool) {
    let mut words = Vec::new();
    let mut obtainable = false;
    for item in items {
        let name = inputs
            .content
            .items
            .item(*item)
            .map_or("", |i| i.name.trim());
        let sources = inputs.source.item_sources.get(&item.0);
        obtainable |= sources.is_some_and(|s| !s.is_empty());
        let how: BTreeSet<String> = sources
            .into_iter()
            .flatten()
            .map(|s| match (s.product, s.on_sale) {
                (Some(product), true) => format!("{} {product}", s.how),
                (Some(product), false) => format!("{} {product}, off sale", s.how),
                (None, _) => s.how.clone(),
            })
            .collect();
        let how: Vec<String> = how.into_iter().collect();
        let how = if how.is_empty() {
            "no source found".to_owned()
        } else if how.len() > MOST_NAMES {
            format!(
                "{} and {} more",
                how.get(..MOST_NAMES).unwrap_or_default().join("; "),
                how.len() - MOST_NAMES
            )
        } else {
            how.join("; ")
        };
        words.push(format!("item {} {name} ({how})", item.0));
    }
    let more = words.len().saturating_sub(MOST_NAMES);
    if more > 0 {
        words.truncate(MOST_NAMES);
        words.push(format!("{more} more items"));
    }
    (words, obtainable)
}

fn monster_user(
    inputs: &Inputs<'_>,
    turns: &[crate::source::Turn],
    casters: Option<&Vec<i32>>,
    seen: &[&ObservedUser],
    mut words: Vec<String>,
) -> Used {
    let mut by_npc: BTreeMap<i32, BTreeSet<String>> = BTreeMap::new();
    for turn in turns {
        by_npc.entry(turn.npc).or_default().insert(when(turn));
    }
    for npc in casters.into_iter().flatten() {
        by_npc
            .entry(*npc)
            .or_default()
            .insert("its skill list".to_owned());
    }
    for observed in seen {
        words.push(format!("observed: {}", observed.evidence));
        for npc in &observed.npcs {
            by_npc.entry(*npc).or_default().insert(observed.how.clone());
        }
    }
    let open = &inputs.settings.kinds.open_zones;
    let mut open_zone = None;
    let mut listed: Vec<(usize, String)> = Vec::new();
    for (npc, when) in &by_npc {
        let mut rank = usize::MAX;
        let mut zones: BTreeSet<String> = BTreeSet::new();
        for place in inputs.source.places.get(npc).into_iter().flatten() {
            let position = open
                .iter()
                .position(|z| *z == place.zone)
                .filter(|_| place.is_default_level);
            if let Some(position) = position {
                rank = rank.min(position);
            }
            zones.insert(format!(
                "{}{}{}",
                place.name,
                if position.is_some() { ", open" } else { "" },
                if place.is_enabled { "" } else { ", group off" }
            ));
        }
        if rank < usize::MAX {
            open_zone = Some(open_zone.map_or(rank, |best: usize| best.min(rank)));
        }
        let name = inputs.source.npc_names.get(npc).map_or("", String::as_str);
        let zones: Vec<String> = zones.into_iter().collect();
        let zones = if zones.is_empty() {
            "placed nowhere".to_owned()
        } else {
            zones.join("; ")
        };
        let when: Vec<&str> = when.iter().map(String::as_str).collect();
        listed.push((
            rank,
            format!("{npc} {name}: {} [{zones}]", when.join(" / ")),
        ));
    }
    listed.sort();
    let more = listed.len().saturating_sub(MOST_NAMES);
    words.extend(listed.into_iter().take(MOST_NAMES).map(|(_, text)| text));
    if more > 0 {
        words.push(format!("{more} more monsters"));
    }
    Used {
        group: Group::Monster,
        caster: Caster::Monster,
        never: casters.is_none().then_some("no_monster_casts_it"),
        obtainable: false,
        words,
        open_zone,
    }
}

/// When a scripted turn fires, by its row (`AgreeTringerInfo`).
fn when(turn: &crate::source::Turn) -> String {
    use ro_content::AgreeTringerInfo as Trigger;
    let radius = if turn.radius_cm > 0.0 {
        format!(", {} m", turn.radius_cm / 100.0)
    } else {
        String::new()
    };
    match u8::try_from(turn.trigger)
        .ok()
        .and_then(|t| Trigger::try_from(t).ok())
    {
        Some(Trigger::HpTringer) => {
            // The column holds a fraction (0.3 to 0.9).
            format!("below {:.0}% HP{radius}", turn.health_threshold * 100.0)
        }
        Some(Trigger::RandomTimeTringer) => format!("at random times{radius}"),
        Some(Trigger::TimeTringer) if turn.wait_seconds > 0.0 => {
            format!("every {} s{radius}", turn.wait_seconds)
        }
        Some(Trigger::TimeTringer) => format!("again and again{radius}"),
        _ => format!("trigger {}{radius}", turn.trigger),
    }
}

/// Whether `kind` is a buff, and of which type.
pub fn buff_type(kind: PartKind) -> Option<i32> {
    match kind {
        PartKind::Buff(n) | PartKind::BuffOnMonster(n) | PartKind::UnnamedBuff(n) => Some(n),
        PartKind::HiddenStun => Some(47),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_game::audit::Part;

    fn audit(refusal: Option<&'static str>, support: &[Support]) -> SkillAudit {
        SkillAudit {
            refusal,
            parts: support
                .iter()
                .map(|s| Part {
                    kind: PartKind::Heal,
                    support: *s,
                    detail: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn the_states_follow_their_order() {
        let built = [Support::Built];
        let half = [Support::Built, Support::Inert];
        assert_eq!(state(&audit(Some("x"), &built), true, true), State::None);
        assert_eq!(state(&audit(None, &half), true, true), State::Stub);
        assert_eq!(state(&audit(None, &[]), true, true), State::Stub);
        assert_eq!(state(&audit(None, &built), false, true), State::Implemented);
        assert_eq!(state(&audit(None, &built), true, false), State::Tested);
        assert_eq!(state(&audit(None, &built), true, true), State::Verified);
        assert!(State::ALL.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_check_counts_until_its_finding_is_repaired_or_the_client_changes() {
        let reviews: Reviews = toml::from_str(
            "[[check]]\nids = [1, 2]\nfinding = \"wrong\"\nwhat = \"x\"\nclient = \"build 2026-12-04\"\n\
             date = \"2026-12-22\"\nby = \"38b\"\n\
             [[fixed]]\nids = [2]\ndate = \"2026-12-23\"\nevidence = \"y\"\n",
        )
        .unwrap();
        let one = checked(&reviews, 1, "17.0.0").unwrap();
        assert!(one.fixed.is_none() && !one.mark.is_current);
        assert!(checked(&reviews, 2, "17.0.0").unwrap().fixed.is_some());
        assert!(
            checked(&reviews, 1, "build 2026-12-04")
                .unwrap()
                .mark
                .is_current
        );
        assert_eq!(checked(&reviews, 3, "17.0.0"), None);
    }

    #[test]
    fn a_set_name_loses_its_slots() {
        assert_eq!(set_name("Acc_PlusBlue_|Earring|Ring|"), "Acc_PlusBlue");
    }
}
