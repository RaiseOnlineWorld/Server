//! The claim check: what a skill's description says, compared with the numbers and the parts of the
//! skill as the engine has them.
//!
//! The texts are written by hand and follow no grammar, so the check reads what is regular (a number
//! beside its unit, a word that names an effect) and says so when it cannot judge: every number of a
//! text yields one [`Claim`], never silence. A difference is a question for the person who checks the
//! row, not a proof: the text may be the wrong side.

use ro_game::audit::{Fact, MANA_COST, PartKind, SkillAudit, Support, Unit};

/// The result of one comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The engine has it.
    Match,
    /// The engine has another value, or not the effect.
    Differs,
    /// The check cannot tell.
    NotReadable,
}

/// One statement of a description and its verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    /// The words of the text.
    pub says: String,
    /// The verdict.
    pub verdict: Verdict,
    /// What the engine has instead, or why the check cannot tell.
    pub engine: String,
}

/// What the check knows of a skill beside its text.
#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    /// The numbers the engine reads.
    pub facts: &'a [Fact],
    /// The parts and their support.
    pub audit: &'a SkillAudit,
    /// Whether a landing can meet a monster.
    pub meets_monsters: bool,
}

/// Every claim of `text`, in its order: the numbers, then the effects, then the limits.
pub fn check(text: &str, subject: &Subject<'_>) -> Vec<Claim> {
    let words = words(text);
    let mut out = numbers(&words, subject.facts);
    out.extend(effects(&words, subject.audit));
    out.extend(limits(text, subject));
    out
}

/// One word of a text: lower case, without the punctuation around it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    text: String,
    /// The number it starts or ends with, if it is one.
    number: Option<Number>,
}

#[derive(Debug, Clone, PartialEq)]
struct Number {
    value: f64,
    /// `%` on either side.
    percent: bool,
    /// Letters written on the number (`10s`, `20sec`, `750HP`).
    suffix: String,
}

impl Eq for Number {}

fn words(text: &str) -> Vec<Word> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"' | '/' | ';'))
        .map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || c == '%')))
        .filter(|w| !w.is_empty())
        .map(|w| {
            let text = w.to_lowercase();
            Word {
                number: number(&text),
                text,
            }
        })
        .collect()
}

/// The number of a word: `50`, `%50`, `50%`, `10s`, `1.5`; `None` for `lv85`, `x2` and the like.
fn number(word: &str) -> Option<Number> {
    let body = word.trim_start_matches('%');
    let end = body
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(body.len());
    let (digits, rest) = body.split_at(end);
    let value: f64 = digits
        .trim_end_matches(['.', ','])
        .replace(',', ".")
        .parse()
        .ok()?;
    Some(Number {
        value,
        percent: body.len() < word.len() || rest.starts_with('%'),
        suffix: rest.trim_start_matches('%').to_owned(),
    })
}

/// The unit of the number `n` that stands before `next` and after `before`, and the factor to the
/// fact's unit; `None` when the text does not say it.
fn unit(n: &Number, before: &[&str], next: &[&str]) -> Option<(Unit, f64)> {
    if n.percent {
        return Some((Unit::Percent, 1.0));
    }
    let name = if n.suffix.is_empty() {
        next.first().copied().unwrap_or_default()
    } else {
        n.suffix.as_str()
    };
    let cooldown = before
        .last()
        .is_some_and(|w| *w == "cd" || *w == "cooldown");
    let time = |factor| {
        Some((
            if cooldown {
                Unit::Cooldown
            } else {
                Unit::Seconds
            },
            factor,
        ))
    };
    match name {
        "s" | "sec" | "secs" | "second" | "seconds" => time(1.0),
        "min" | "mins" | "minute" | "minutes" => time(60.0),
        "h" | "hour" | "hours" => time(3600.0),
        "m" | "meter" | "meters" | "metre" | "metres" => Some((Unit::Metres, 1.0)),
        "hits" | "times" | "arrows" | "arrow" | "targets" => Some((Unit::Count, 1.0)),
        "hp" | "mp" | "mana" | "health" | "damage" | "damages" | "ap" | "def" | "points"
        | "point" | "poison" | "fire" | "additional" | "extra" => Some((Unit::Points, 1.0)),
        _ => before
            .last()
            .is_some_and(|w| {
                [
                    "by",
                    "of",
                    "restore",
                    "heal",
                    "restores",
                    "heals",
                    "additional",
                ]
                .contains(w)
            })
            .then_some((Unit::Points, 1.0)),
    }
}

/// The claims of the numbers of a text.
fn numbers(words: &[Word], facts: &[Fact]) -> Vec<Claim> {
    let text = |i: usize| words.get(i).map(|w| w.text.as_str());
    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let Some(n) = &word.number else { continue };
        let before: Vec<&str> = (i.saturating_sub(2)..i).filter_map(text).collect();
        let next: Vec<&str> = (i + 1..i + 3).filter_map(text).collect();
        let says = [before.as_slice(), &[word.text.as_str()], next.as_slice()]
            .concat()
            .join(" ");
        out.push(match unit(n, &before, &next) {
            None => Claim {
                says,
                verdict: Verdict::NotReadable,
                engine: "the text names no unit the check knows".to_owned(),
            },
            Some((unit, factor)) => {
                let mana = next
                    .iter()
                    .chain(&before)
                    .any(|w| matches!(*w, "mana" | "mp"));
                let known: Vec<&Fact> = facts
                    .iter()
                    .filter(|f| mana || f.name != MANA_COST)
                    .collect();
                judge(says, unit, n.value * factor, &known)
            }
        });
    }
    out
}

fn judge(says: String, unit: Unit, value: f64, facts: &[&Fact]) -> Claim {
    let of_unit: Vec<&Fact> = facts.iter().copied().filter(|f| f.unit == unit).collect();
    // "Deals 25% more" stands in a row as 125, "+50% speed" as 150.
    let same = |f: &&&Fact| {
        (f.value - value).abs() < 0.05
            || (unit == Unit::Percent && (f.value - 100.0 - value).abs() < 0.05)
    };
    if let Some(fact) = of_unit.iter().find(same) {
        return Claim {
            says,
            verdict: Verdict::Match,
            engine: fact.name.to_owned(),
        };
    }
    if of_unit.is_empty() {
        return Claim {
            says,
            verdict: Verdict::NotReadable,
            engine: format!("the engine reads no {} of this skill", unit_name(unit)),
        };
    }
    let has: Vec<String> = of_unit
        .iter()
        .map(|f| format!("{} {}", f.name, trimmed(f.value)))
        .collect();
    Claim {
        says,
        verdict: Verdict::Differs,
        engine: has.join(", "),
    }
}

fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::Percent => "percent",
        Unit::Seconds => "duration",
        Unit::Cooldown => "cooldown",
        Unit::Metres => "distance",
        Unit::Points => "amount",
        Unit::Count => "count",
    }
}

/// A number without needless zeros.
pub fn trimmed(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A word that names an effect, and the kinds of parts that are that effect.
type EffectWord = (&'static [&'static str], &'static str, fn(PartKind) -> bool);

const EFFECTS: &[EffectWord] = &[
    (&["stun", "stuns", "stunned", "stunning"], "a stun", |k| {
        matches!(k, PartKind::HiddenStun | PartKind::Buff(47))
    }),
    (&["slow", "slows", "slowed", "slowing"], "a slow", |k| {
        matches!(k, PartKind::Buff(40 | 6))
    }),
    (&["blind", "blinds", "blinding"], "a blinding", |k| {
        k == PartKind::Buff(20)
    }),
    (&["silence", "silences"], "a silence", |k| {
        k == PartKind::Buff(32)
    }),
    (
        &["heal", "heals", "restore", "restores", "recover"],
        "a healing",
        |k| {
            matches!(
                k,
                PartKind::Heal
                    | PartKind::Mana
                    | PartKind::HealOverTime
                    | PartKind::ManaOverTime
                    | PartKind::RestoreOverTime
                    | PartKind::Drain
            )
        },
    ),
    (
        &["invisible", "stealth", "invisibility"],
        "invisibility",
        |k| matches!(k, PartKind::Stealth(_) | PartKind::Detection),
    ),
    (&["teleport", "teleports", "blink"], "a teleport", |k| {
        matches!(k, PartKind::Warp(_) | PartKind::Dash)
    }),
    (
        &["bleeding", "burn", "burns", "burned", "poisons"],
        "damage over time",
        |k| k == PartKind::DamageOverTime,
    ),
    (
        &["reflect", "reflects", "reflecting"],
        "a reflection",
        |k| matches!(k, PartKind::Buff(25 | 30 | 240)),
    ),
    (&["critical", "crit"], "a critical chance", |k| {
        matches!(k, PartKind::Buff(177 | 178))
    }),
    (&["absorb", "absorbs"], "an absorption", |k| {
        matches!(k, PartKind::Buff(173 | 210 | 248 | 251))
    }),
    (&["gains", "drain", "drains"], "a drain", |k| {
        k == PartKind::Drain
    }),
    (&["repairs", "repair"], "a repair", |k| {
        k == PartKind::DirectType(35)
    }),
    (&["immortal", "immune"], "an immunity", |k| {
        matches!(k, PartKind::Buff(180 | 29 | 219))
    }),
    (&["revive", "resurrects", "resurrect"], "a revival", |k| {
        matches!(k, PartKind::Resurrect | PartKind::SelfRevive)
    }),
];

/// The claims of the words that name an effect: the engine must have a built part that is it.
fn effects(words: &[Word], audit: &SkillAudit) -> Vec<Claim> {
    let mut out = Vec::new();
    for (names, effect, is) in EFFECTS {
        let Some(word) = words.iter().find(|w| names.contains(&w.text.as_str())) else {
            continue;
        };
        let parts: Vec<_> = audit.parts.iter().filter(|p| is(p.kind)).collect();
        let (verdict, engine) = if parts.iter().any(|p| p.support == Support::Built) {
            (Verdict::Match, format!("{effect} is built"))
        } else if parts.is_empty() {
            (
                Verdict::Differs,
                format!("the row has no part that is {effect}"),
            )
        } else {
            (
                Verdict::Differs,
                format!("{effect} is in the row and does nothing"),
            )
        };
        out.push(Claim {
            says: format!("\"{}\"", word.text),
            verdict,
            engine,
        });
    }
    out
}

/// The claims about whom a skill spares and what ends it.
fn limits(text: &str, subject: &Subject<'_>) -> Vec<Claim> {
    let text = text.to_lowercase().replace('’', "'");
    let mut out = Vec::new();
    let spares = |whom: &str| {
        [
            "doesn't work on ",
            "does not work on ",
            "doesn't affect ",
            "doesn't trigger on ",
        ]
        .iter()
        .any(|start| text.contains(&format!("{start}{whom}")))
    };
    if spares("monsters") {
        let (verdict, engine) = if !subject.audit.is_cast() {
            (Verdict::NotReadable, "the skill is never cast")
        } else if subject.meets_monsters {
            (Verdict::Differs, "nothing spares a monster")
        } else {
            (Verdict::NotReadable, "the skill targets no enemy")
        };
        out.push(Claim {
            says: "does not work on monsters".to_owned(),
            verdict,
            engine: engine.to_owned(),
        });
    }
    if spares("bosses") {
        let sleeps = subject
            .audit
            .parts
            .iter()
            .any(|p| p.kind == PartKind::Sleep);
        out.push(Claim {
            says: "does not work on bosses".to_owned(),
            verdict: if sleeps {
                Verdict::Match
            } else {
                Verdict::Differs
            },
            engine: if sleeps {
                "a boss resists a sleep"
            } else {
                "nothing spares a boss"
            }
            .to_owned(),
        });
    }
    let until_move = [
        "until you move",
        "until moving",
        "moves become visible",
        "moving cancels",
    ];
    if until_move.iter().any(|t| text.contains(t)) {
        let ends = subject.audit.parts.iter().any(|p| {
            matches!(p.kind, PartKind::Stealth(_)) && p.detail.ends_with("a move ends it")
        });
        out.push(Claim {
            says: "a move ends it".to_owned(),
            verdict: if ends {
                Verdict::Match
            } else {
                Verdict::Differs
            },
            engine: if ends {
                "a move ends it"
            } else {
                "no part ends with a move"
            }
            .to_owned(),
        });
    }
    out
}

#[cfg(test)]
mod tests;
