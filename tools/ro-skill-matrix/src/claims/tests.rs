use ro_game::audit::Part;

use super::*;

fn fact(name: &'static str, unit: Unit, value: f64) -> Fact {
    Fact { name, unit, value }
}

fn audit(parts: &[(PartKind, Support)]) -> SkillAudit {
    SkillAudit {
        refusal: None,
        parts: parts
            .iter()
            .map(|(kind, support)| Part {
                kind: *kind,
                support: *support,
                detail: String::new(),
            })
            .collect(),
    }
}

fn verdicts(text: &str, facts: &[Fact], parts: &[(PartKind, Support)]) -> Vec<(String, Verdict)> {
    let audit = audit(parts);
    let subject = Subject {
        facts,
        audit: &audit,
        meets_monsters: true,
    };
    check(text, &subject)
        .into_iter()
        .map(|c| (c.says, c.verdict))
        .collect()
}

#[test]
fn a_number_is_compared_in_its_unit() {
    let facts = [
        fact("over time", Unit::Points, 1500.0),
        fact("duration", Unit::Seconds, 20.0),
        fact("cooldown", Unit::Cooldown, 60.0),
    ];
    let found = verdicts(
        "Restore 1500 HP in total for 25 seconds CD: 60 sec",
        &facts,
        &[(PartKind::HealOverTime, Support::Built)],
    );
    let verdicts: Vec<Verdict> = found.iter().map(|(_, v)| *v).collect();
    assert_eq!(
        verdicts,
        [
            Verdict::Match,
            Verdict::Differs,
            Verdict::Match,
            Verdict::Match
        ],
        "{found:?}"
    );
}

#[test]
fn a_percent_is_read_on_either_side_and_above_the_neutral_hundred() {
    let facts = [fact("damage", Unit::Percent, 250.0)];
    assert_eq!(
        verdicts("Deal %250 of basic damage", &facts, &[])[0].1,
        Verdict::Match
    );
    let speed = [fact("movement speed %", Unit::Percent, 50.0)];
    assert_eq!(
        verdicts("running speed by 50% for", &speed, &[])[0].1,
        Verdict::Match
    );
    let more = [fact("damage", Unit::Percent, 125.0)];
    assert_eq!(verdicts("25% more", &more, &[])[0].1, Verdict::Match);
    assert_eq!(verdicts("30% more", &more, &[])[0].1, Verdict::Differs);
}

#[test]
fn minutes_and_hours_become_seconds_and_metres_stay() {
    let facts = [
        fact("duration", Unit::Seconds, 3600.0),
        fact("distance", Unit::Metres, 20.0),
    ];
    for text in ["for 60 min", "for 1h", "for 1 hour", "Jump 20m forward"] {
        assert_eq!(verdicts(text, &facts, &[])[0].1, Verdict::Match, "{text}");
    }
}

#[test]
fn a_number_the_check_cannot_judge_is_reported() {
    let found = verdicts("(Lv1-Lv85) up to 3 friends by 10", &[], &[]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|(_, v)| *v == Verdict::NotReadable));
}

#[test]
fn an_effect_word_needs_a_built_part() {
    let stun = "Stuns the target";
    let built = [(PartKind::HiddenStun, Support::Built)];
    assert_eq!(verdicts(stun, &[], &built)[0].1, Verdict::Match);
    assert_eq!(verdicts(stun, &[], &[])[0].1, Verdict::Differs);
    let inert = [(PartKind::Buff(20), Support::Inert)];
    assert_eq!(
        verdicts("makes the enemies blind", &[], &inert)[0].1,
        Verdict::Differs
    );
}

#[test]
fn a_spared_monster_needs_a_rule() {
    let hit = [(PartKind::MeleeHit, Support::Built)];
    assert_eq!(
        verdicts("Doesn't work on monsters.", &[], &hit),
        [("does not work on monsters".to_owned(), Verdict::Differs)]
    );
    assert_eq!(
        verdicts(
            "Doesn’t work on bosses",
            &[],
            &[(PartKind::Sleep, Support::Built)]
        )[0]
        .1,
        Verdict::Match
    );
}

#[test]
fn the_mana_cost_is_compared_only_when_the_text_speaks_of_mana() {
    let facts = [fact(MANA_COST, Unit::Points, 185.0)];
    assert_eq!(
        verdicts("Sacrifices 185 mana points", &facts, &[])[0].1,
        Verdict::Match
    );
    assert_eq!(
        verdicts("+ 20 additional damage", &facts, &[])[0].1,
        Verdict::NotReadable
    );
}
