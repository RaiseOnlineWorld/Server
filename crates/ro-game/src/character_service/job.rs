//! The job buttons: the port of `GetClassByJobChange` (`0x1455259D0`, verified), which the server half
//! of `JobChangeRequest` calls to turn a button into a class.

use ro_content::PlayerClass;

/// The class button `job` (1 warrior, 2 rogue, 3 mage, 4 priest) leads to from `class`; any other number
/// is the function's default, which for most classes is the class itself.
///
/// The body is a switch with rows of its own, kept as they are: a priest of nation 1 (111, 112) gets the
/// mage from the priest's button and itself from the mage's, and 105 and 107 lead to first-step classes.
/// A character is made as 106, 108, 110 or 112 and their counterparts from 206
/// (`content.class_start`), so of those rows only 112's is met in play.
pub fn class_of_button(class: PlayerClass, job: i32) -> Option<PlayerClass> {
    let to = match (u8::from(class), job) {
        (101..=104, 1) => 101,
        (101..=105 | 107, 2) if u8::from(class) != 107 => 102,
        (101..=105 | 107, 3) => 103,
        (101..=105 | 107, 4) => 104,
        (107, 1) => 101,
        (109 | 111, 1) => 105,
        (109 | 111, 2) => 107,
        (109, 4) => 111,
        (111, 4) => 109,
        (106 | 108 | 110 | 112, 1) => 106,
        (106 | 108 | 110 | 112, 2) => 108,
        (106 | 108 | 110, 3) | (112, 4) => 110,
        (106 | 108 | 110, 4) => 112,
        (201..=204, 1..=4) => first_step(201, job)?,
        (205 | 207 | 209 | 211, 1..=4) => step_by_two(205, job)?,
        (206 | 208 | 210 | 212, 1..=4) => step_by_two(206, job)?,
        (own, _) => own,
    };
    PlayerClass::try_from(to).ok()
}

/// `first`, `first + 1`, … for the buttons 1, 2, ….
fn first_step(first: u8, job: i32) -> Option<u8> {
    first.checked_add(u8::try_from(job.checked_sub(1)?).ok()?)
}

/// `first`, `first + 2`, … for the buttons 1, 2, ….
fn step_by_two(first: u8, job: i32) -> Option<u8> {
    first.checked_add(u8::try_from(job.checked_sub(1)?.checked_mul(2)?).ok()?)
}

/// Whether a button leads from `class` to `to`.
pub fn is_offered(class: PlayerClass, to: PlayerClass) -> bool {
    (1..=4).any(|job| class_of_button(class, job) == Some(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of the decompiled switch.
    #[test]
    fn every_class_follows_the_clients_switch() {
        const ROWS: [(u8, [u8; 4]); 24] = [
            (101, [101, 102, 103, 104]),
            (102, [101, 102, 103, 104]),
            (103, [101, 102, 103, 104]),
            (104, [101, 102, 103, 104]),
            (105, [105, 102, 103, 104]),
            (106, [106, 108, 110, 112]),
            (107, [101, 107, 103, 104]),
            (108, [106, 108, 110, 112]),
            (109, [105, 107, 109, 111]),
            (110, [106, 108, 110, 112]),
            (111, [105, 107, 111, 109]),
            (112, [106, 108, 112, 110]),
            (201, [201, 202, 203, 204]),
            (202, [201, 202, 203, 204]),
            (203, [201, 202, 203, 204]),
            (204, [201, 202, 203, 204]),
            (205, [205, 207, 209, 211]),
            (206, [206, 208, 210, 212]),
            (207, [205, 207, 209, 211]),
            (208, [206, 208, 210, 212]),
            (209, [205, 207, 209, 211]),
            (210, [206, 208, 210, 212]),
            (211, [205, 207, 209, 211]),
            (212, [206, 208, 210, 212]),
        ];
        for (class, expected) in ROWS {
            let class = PlayerClass::try_from(class).unwrap_or(PlayerClass::PlayerClassMax);
            let got: Vec<Option<u8>> = (1..=4)
                .map(|job| class_of_button(class, job).map(u8::from))
                .collect();
            assert_eq!(got, expected.map(Some), "{class:?}");
        }
    }

    #[test]
    fn no_button_leads_to_the_other_nation() {
        assert!(is_offered(PlayerClass::Warlord, PlayerClass::Archmage));
        assert!(!is_offered(
            PlayerClass::Warlord,
            PlayerClass::ProteanArchmage
        ));
        assert!(!is_offered(PlayerClass::Warlord, PlayerClass::LunaskarMage));
    }
}
