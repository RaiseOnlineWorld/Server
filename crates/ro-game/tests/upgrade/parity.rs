//! The decision rule of the upgrade parity protocol: recomputed from its constants and compared with the
//! table the user decides by (`docs/phase-4/upgrade-parity.md` §3), and the judge of a recorded outcome
//! on constructed sequences. The test against the official sample is the binary `upgrade_parity`.

use super::upgrade_parity::{
    Attempt, H0, LAST, Rule, Sample, Shown, Verdict, judge_shown, parse, replay,
};

/// The table of §3: failures, "lower" at most this many successes, "accepted" from, "higher" from.
const TABLE: [(Option<u32>, Option<u32>, Option<u32>); 20] = [
    (None, None, Some(22)),
    (None, None, Some(29)),
    (None, None, Some(36)),
    (None, None, Some(42)),
    (None, Some(13), None),
    (None, Some(15), None),
    (None, Some(16), None),
    (None, Some(18), None),
    (Some(0), Some(20), None),
    (Some(2), Some(22), None),
    (Some(4), Some(23), None),
    (Some(5), Some(25), None),
    (Some(7), Some(26), None),
    (Some(9), Some(26), None),
    (Some(11), Some(26), None),
    (Some(12), Some(26), None),
    (Some(14), Some(26), None),
    (Some(16), Some(26), None),
    (Some(17), Some(26), None),
    (Some(19), Some(26), None),
];

/// The table's verdict of a state.
fn by_table(successes: u32, failures: u32) -> Verdict {
    let Some((low, accept, high)) = TABLE.get(failures as usize).copied() else {
        return Verdict::Lower;
    };
    if low.is_some_and(|low| successes <= low) {
        Verdict::Lower
    } else if accept.is_some_and(|accept| successes >= accept) {
        Verdict::Accepted
    } else if high.is_some_and(|high| successes >= high) {
        Verdict::Higher
    } else {
        Verdict::GoOn
    }
}

/// Every state the test can reach has the same verdict in the document and computed from the constants.
#[test]
fn the_written_table_is_the_computed_rule() {
    let rule = Rule::computed();
    let mut open = vec![(0, 0)];
    let mut seen = std::collections::BTreeSet::new();
    let mut stops = [0; 3];
    while let Some((s, f)) = open.pop() {
        if !seen.insert((s, f)) {
            continue;
        }
        let verdict = rule.at(s, f);
        assert_eq!(verdict, by_table(s, f), "S = {s}, F = {f}");
        match verdict {
            Verdict::GoOn => {
                assert!(s + f < LAST, "the last attempt ends the test");
                open.extend([(s + 1, f), (s, f + 1)]);
            }
            Verdict::Accepted => stops[0] += 1,
            Verdict::Lower => stops[1] += 1,
            Verdict::Higher => stops[2] += 1,
        }
    }
    // Vacuum guard: every column of the table was reached.
    assert!(seen.len() > 300, "{}", seen.len());
    assert!(stops.iter().all(|n| *n >= 4), "{stops:?}");
}

fn at_6(success: bool, count: usize) -> Vec<Attempt> {
    vec![Attempt { grade: 6, success }; count]
}

/// A constructed sequence of the shortest accepted length: 4 failures, 13 successes at +6, 17 climbs.
fn accepted() -> Sample {
    let mut attempts: Vec<Attempt> = (1..=5)
        .flat_map(|grade| {
            vec![
                Attempt {
                    grade,
                    success: true
                };
                17
            ]
        })
        .collect();
    attempts.extend(at_6(false, 4));
    attempts.extend(at_6(true, 13));
    Sample {
        previews: 1,
        attempts,
    }
}

/// The judge accepts only an accepted sequence, whole, judged by the chances the table holds.
#[test]
fn the_judge_is_red_for_everything_but_an_accepted_sequence() {
    let good = accepted();
    assert_eq!(good.judge(&H0), Ok(()));

    let mut rates = H0;
    rates[5] = 6_500;
    assert!(good.judge(&rates).unwrap_err().contains("new"));

    let mut unfinished = good.clone();
    unfinished.attempts.pop();
    assert!(
        unfinished
            .judge(&H0)
            .unwrap_err()
            .contains("without a stop")
    );

    let mut failed_below = good.clone();
    failed_below.attempts.truncate(3);
    failed_below.attempts.push(Attempt {
        grade: 4,
        success: false,
    });
    assert!(failed_below.judge(&H0).unwrap_err().contains("rejected"));

    assert_eq!(replay(&at_6(false, 8)), Ok(Verdict::Lower));
    assert_eq!(replay(&at_6(true, 22)), Ok(Verdict::Higher));
    assert!(replay(&at_6(true, 23)).is_err(), "goes on after the stop");

    let mut few_climbs = good.clone();
    few_climbs.attempts.remove(0);
    assert!(few_climbs.judge(&H0).unwrap_err().contains("+1"));

    let mut no_preview = good;
    no_preview.previews = 0;
    assert!(no_preview.judge(&H0).unwrap_err().contains("preview"));
}

#[test]
fn shown_chances_must_equal_observed_rows_exactly() {
    let shown: Vec<Shown> = (1..=6)
        .zip(H0)
        .map(|(grade, basis_points)| Shown {
            grade,
            basis_points,
            evidence: "constructed".to_owned(),
        })
        .collect();
    let rows = H0.map(|rate| (rate, true));
    assert_eq!(judge_shown(&shown, &rows), Ok(()));
    let mut guessed = rows;
    guessed[2].1 = false;
    assert!(judge_shown(&shown, &guessed).is_err());
    let mut other = rows;
    other[5].0 = 7_501;
    assert!(judge_shown(&shown, &other).is_err());
    assert!(judge_shown(&shown[1..], &rows).is_err());
    assert!(judge_shown(&shown, &rows[..5]).is_err());
}

#[test]
fn a_recorded_outcome_is_read_whole() {
    let read = parse(
        r#"{"sample": {"previews": 1, "attempts": [{"grade": 1, "success": true}]},
            "shown": [{"class": 1, "scroll": 379221000, "grade": 6, "basis_points": 7500,
                       "evidence": "frame 1"},
                      {"class": 2, "scroll": 379221000, "grade": 6, "basis_points": 1,
                       "evidence": "frame 2"}]}"#,
    );
    assert_eq!(read.sample.unwrap().attempts.len(), 1);
    assert_eq!(read.shown.unwrap().len(), 1, "the other class is left out");
    assert_eq!(parse("{}"), super::upgrade_parity::Recorded::default());
}
