//! The constant tables of the scripts, from the enums of the catalog.

use ro_protocol::enums::{EPlayerClass, Nation};

/// A constant table: its name and its values.
pub(super) struct Constants {
    pub(super) name: &'static str,
    pub(super) values: Vec<(&'static str, u8)>,
}

/// Every constant table.
pub(super) fn tables() -> [Constants; 2] {
    // The two nations of a player; `ALL` and `NONE` are values of data rows.
    let nations = [("Karus", Nation::Karus), ("Elmorad", Nation::Elmorad)];
    let classes = [
        ("LunaskarWarrior", EPlayerClass::LunaskarWarrior),
        ("LunaskarRogue", EPlayerClass::LunaskarRogue),
        ("LunaskarMage", EPlayerClass::LunaskarMage),
        ("LunaskarPriest", EPlayerClass::LunaskarPriest),
        ("Warrior", EPlayerClass::Warrior),
        ("Warlord", EPlayerClass::Warlord),
        ("Rogue", EPlayerClass::Rogue),
        ("BountyHunter", EPlayerClass::BountyHunter),
        ("Magician", EPlayerClass::Magician),
        ("Archmage", EPlayerClass::Archmage),
        ("Priest", EPlayerClass::Priest),
        ("Paladin", EPlayerClass::Paladin),
        ("ProteanWarrior", EPlayerClass::ProteanWarrior),
        ("ProteanRogue", EPlayerClass::ProteanRogue),
        ("ProteanMage", EPlayerClass::ProteanMage),
        ("ProteanPriest", EPlayerClass::ProteanPriest),
        ("ProteanWarriorNormal", EPlayerClass::ProteanWarriorNormal),
        ("ProteanKnight", EPlayerClass::ProteanKnight),
        ("ProteanRogueNormal", EPlayerClass::ProteanRogueNormal),
        ("ProteanBountyHunter", EPlayerClass::ProteanBountyHunter),
        ("ProteanMagician", EPlayerClass::ProteanMagician),
        ("ProteanArchmage", EPlayerClass::ProteanArchmage),
        ("ProteanPriestNormal", EPlayerClass::ProteanPriestNormal),
        ("ProteanPaladin", EPlayerClass::ProteanPaladin),
    ];
    [
        Constants {
            name: "Nation",
            values: nations.map(|(name, value)| (name, value.into())).into(),
        },
        Constants {
            name: "Class",
            values: classes.map(|(name, value)| (name, value.into())).into(),
        },
    ]
}
