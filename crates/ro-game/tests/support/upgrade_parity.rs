//! The pre-registered decision rule of the upgrade parity test (`docs/phase-4/upgrade-parity.md`,
//! approved as K188) and the reader of its recorded outcome, shared by the unit tests
//! (`upgrade/parity.rs`) and the acceptance binary (`upgrade_parity.rs`). Nothing here is a sample.

use serde_json::Value;

/// Common class, the scroll and the grades of the protocol (§2).
pub const CLASS: i32 = 1;
pub const SCROLL: i32 = 379_221_000;
/// The grade whose chance is tested; the grades 1 to 5 below it must never fail (rule A).
pub const TESTED_GRADE: i32 = 6;
/// The chances the rule was computed for, in ten-thousandths, +1 to +6 (H0).
pub const H0: [i32; 6] = [10_000, 10_000, 10_000, 10_000, 10_000, 7_500];
/// The last attempt at +6.
pub const LAST: u32 = 45;
/// The shortest way to "accepted" (§8 A 3).
pub const SHORTEST: usize = 17;

const P0: f64 = 0.75;
const LOW: f64 = 0.50;
const HIGH: f64 = 0.95;
/// Each side of the exact binomial limit of the last attempt (§3).
const LAST_SIDE: f64 = 0.005;

/// Where the sequential test stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No decision yet.
    GoOn,
    /// The table's chance is accepted.
    Accepted,
    /// The chance is lower.
    Lower,
    /// The chance is higher.
    Higher,
}

/// The verdict of every state (successes, failures) of at most [`LAST`] attempts.
#[derive(Debug, Clone)]
pub struct Rule {
    states: Vec<Vec<Verdict>>,
}

impl Rule {
    /// Computes the rule from the constants of §3: the two sums, the exact limits of the last attempt,
    /// and "a state from which only one result is still possible ends the test at once".
    pub fn computed() -> Self {
        let last = LAST as usize;
        let (low_limit, high_limit) = last_limits();
        let mut states = vec![vec![Verdict::GoOn; last + 1]; last + 1];
        for n in (0..=last).rev() {
            for s in 0..=n {
                let f = n - s;
                let sums = by_sums(s, f);
                states[s][f] = if sums != Verdict::GoOn {
                    sums
                } else if n == last {
                    if s <= low_limit {
                        Verdict::Lower
                    } else if s >= high_limit {
                        Verdict::Higher
                    } else {
                        Verdict::Accepted
                    }
                } else if states[s + 1][f] == states[s][f + 1] {
                    states[s + 1][f]
                } else {
                    Verdict::GoOn
                };
            }
        }
        Self { states }
    }

    pub fn at(&self, successes: u32, failures: u32) -> Verdict {
        self.states[successes as usize][failures as usize]
    }
}

/// The two probability ratio tests of §3.
fn by_sums(s: usize, f: usize) -> Verdict {
    let count = |n: usize| f64::from(u32::try_from(n).unwrap());
    let sum = |p: f64| count(s) * (P0 / p).ln() + count(f) * ((1.0 - P0) / (1.0 - p)).ln();
    let (low, high) = (sum(LOW), sum(HIGH));
    let reject = (0.005_f64 / 0.9).ln();
    let accept = (0.995_f64 / 0.1).ln();
    if low <= reject {
        Verdict::Lower
    } else if high <= reject {
        Verdict::Higher
    } else if low >= accept && high >= accept {
        Verdict::Accepted
    } else {
        Verdict::GoOn
    }
}

/// The exact two-sided binomial limits of the last attempt: the most successes that reject "lower" and
/// the fewest that reject "higher".
fn last_limits() -> (usize, usize) {
    let mut probability = (1.0 - P0).powi(i32::try_from(LAST).unwrap());
    let mut densities = Vec::new();
    for s in 0..=LAST {
        densities.push(probability);
        probability *= f64::from(LAST - s) / f64::from(s + 1) * P0 / (1.0 - P0);
    }
    let within = |tail: &mut f64, p: &f64| {
        *tail += p;
        *tail <= LAST_SIDE
    };
    let mut tail = 0.0;
    let low = densities
        .iter()
        .take_while(|p| within(&mut tail, p))
        .count();
    tail = 0.0;
    let high = densities
        .iter()
        .rev()
        .take_while(|p| within(&mut tail, p))
        .count();
    (low - 1, densities.len() - high)
}

/// One recorded real upgrade: the item's grade before it and whether it succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    pub grade: i32,
    pub success: bool,
}

/// Replays `attempts` in order through §3; the attempts after a stop are an error.
pub fn replay(attempts: &[Attempt]) -> Result<Verdict, String> {
    let rule = Rule::computed();
    let (mut successes, mut failures) = (0, 0);
    let mut verdict = Verdict::GoOn;
    for (i, attempt) in attempts.iter().enumerate() {
        if verdict != Verdict::GoOn {
            return Err(format!("attempt {i} after the test had stopped"));
        }
        match attempt.grade {
            1..TESTED_GRADE if attempt.success => {}
            1..TESTED_GRADE => verdict = Verdict::Lower,
            TESTED_GRADE => {
                if attempt.success {
                    successes += 1;
                } else {
                    failures += 1;
                }
                verdict = rule.at(successes, failures);
            }
            other => return Err(format!("attempt {i} at grade {other}")),
        }
    }
    Ok(verdict)
}

/// A recorded sample (§8 path A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub previews: usize,
    pub attempts: Vec<Attempt>,
}

impl Sample {
    /// §8 path A, points 1 to 3, against the chances `content.upgrade_rate` holds now.
    pub fn judge(&self, rates: &[i32]) -> Result<(), String> {
        if rates != H0 {
            return Err(format!(
                "the table holds {rates:?}, not the chances {H0:?} the rule was computed for: a new \
                 rule has to be written down before a new run (§7)"
            ));
        }
        match replay(&self.attempts)? {
            Verdict::Accepted => {}
            Verdict::GoOn => return Err("the sequence ends without a stop".to_owned()),
            rejected => return Err(format!("rejected: the chance is {rejected:?}")),
        }
        for grade in 1..=TESTED_GRADE {
            let made = self.attempts.iter().filter(|a| a.grade == grade).count();
            if made < SHORTEST {
                return Err(format!("{made} attempts at +{grade}, {SHORTEST} needed"));
            }
        }
        if self.previews == 0 {
            return Err("no preview was recorded".to_owned());
        }
        Ok(())
    }
}

/// One chance read off the window (§8 path B): the percentage in hundredths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub grade: i32,
    pub basis_points: i32,
    pub evidence: String,
}

/// §8 path B, points 1 and 2 for the rows `(chance, is observed)` of +1 to +6.
pub fn judge_shown(shown: &[Shown], rows: &[(i32, bool)]) -> Result<(), String> {
    for (grade, (rate, observed)) in (1..=TESTED_GRADE).zip(rows) {
        let reading = shown
            .iter()
            .find(|s| s.grade == grade)
            .ok_or_else(|| format!("no reading for +{grade}"))?;
        if reading.evidence.is_empty() {
            return Err(format!(
                "the reading of +{grade} names no frame or screenshot"
            ));
        }
        if reading.basis_points != *rate || !observed {
            return Err(format!(
                "+{grade}: shown {}, the table holds {rate} (observed: {observed})",
                reading.basis_points
            ));
        }
    }
    if rows.len() != H0.len() {
        return Err(format!("{} rows of {}", rows.len(), H0.len()));
    }
    Ok(())
}

/// What the observation recorded; an absent part was not recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorded {
    pub sample: Option<Sample>,
    pub shown: Option<Vec<Shown>>,
}

/// The recorded outcome: `{"sample": {"previews": n, "attempts": [{"grade": g, "success": b}, ...]},
/// "shown": [{"class": 1, "scroll": s, "grade": g, "basis_points": p, "evidence": "..."}]}`, either part
/// absent. A text that cannot be read whole fails.
pub fn parse(text: &str) -> Recorded {
    let root: Value = serde_json::from_str(text).unwrap();
    let int = |value: &Value, key: &str| i32::try_from(value[key].as_i64().unwrap()).unwrap();
    let list = |value: &Value| value.as_array().unwrap().clone();
    Recorded {
        sample: root.get("sample").map(|sample| Sample {
            previews: usize::try_from(sample["previews"].as_u64().unwrap()).unwrap(),
            attempts: list(&sample["attempts"])
                .iter()
                .map(|a| Attempt {
                    grade: int(a, "grade"),
                    success: a["success"].as_bool().unwrap(),
                })
                .collect(),
        }),
        shown: root.get("shown").map(|shown| {
            list(shown)
                .iter()
                .filter(|r| int(r, "class") == CLASS && int(r, "scroll") == SCROLL)
                .map(|r| Shown {
                    grade: int(r, "grade"),
                    basis_points: int(r, "basis_points"),
                    evidence: r["evidence"].as_str().unwrap().to_owned(),
                })
                .collect()
        }),
    }
}
