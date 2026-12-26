//! The announcement of a rare drop to every player (K301 (2), K308 (5), K309 (5), K310; Phase 8 Task 27,
//! G-P4-62, Q17). The announcement of a high upgrade is [`crate::upgrade::announce`].
//!
//! **Which item.** The item data has no column that marks an item for an announcement: none of the
//! columns of `content.item` (Rise `ITEMEXT_n`, builds 2026-12-04 and 2026-12-17) means it
//! (`docs/data/tables/item.md`; `drop_rate` holds 0 or 1 without a resolved meaning and is not read).
//! So, by K308 (5), the unique items are announced: the three unique qualities of `item_class`
//! (`EItemClassQuality` 33, 34 and 35; 7,198 of the 27,711 item rows of build 2026-12-17). By K309 (5)
//! the qualities above unique are announced as well: every legendary and mythic member of the enum,
//! their jewellery and regenerated variants included (36 to 41; build 2026-12-17 has rows of 36 and 39
//! only: 177 and 177). By K310 the ancient quality (42; 205 rows, 164 of them plain weapons) is never
//! announced. [`ANNOUNCED_QUALITIES`] holds the nine. The enum's
//! `RewindableEquipment` (100, the relics and Nyra) is a kind of item, not a grade above unique, and is
//! not announced; nor are the plain qualities below unique (0 to 5).
//!
//! **The carrier.** The official server's own card of a drop, the clan socket's `shout-iteminfo`
//! (`ShoutItemInfoClanSocket`, `EShoutItemInfoType` 1 to 3), has known keys but was never captured
//! with values (`docs/phase-2/official-session.md` S3, `docs/phase-6/re-clan.md`): several of its keys
//! have no resolved meaning, so it is not sent (R-PROTO-1). The announcement is the `notice-message`
//! banner every verified clan socket gets, the carrier of the GM's global notice
//! ([`GmNoticeScope::Everyone`], official session 3 S3.2). Its text is ours (guessed): Turkish and
//! English in one line, Turkish first, as the outage notices (K300 (1): the game tells the server no
//! language of the player).
//!
//! **When.** After the commit of the pick-up that put the item into the player's inventory
//! (`instance::loot::announce`): never at the roll, never for a refused pick-up, and never with a
//! chance.

use ro_content::ItemDef;
use ro_protocol::enums::EItemClassQuality;

use crate::gm::{GmNotice, GmNoticeScope};

/// The item qualities whose drop is announced: the unique ones (K308 (5)) and the legendary and mythic
/// ones above them (K309 (5)); never the ancient one (K310).
pub const ANNOUNCED_QUALITIES: [EItemClassQuality; 9] = [
    EItemClassQuality::UniqueArmorWeapon,
    EItemClassQuality::UniqueJewelries,
    EItemClassQuality::UniqueRegeneratedArmorWeapon,
    EItemClassQuality::LegendaryArmorWeapon,
    EItemClassQuality::LegendaryJewelries,
    EItemClassQuality::LegendaryRegeneratedArmorWeapon,
    EItemClassQuality::MythicArmorWeapon,
    EItemClassQuality::MythicJewelries,
    EItemClassQuality::MythicRegeneratedArmorWeapon,
];

/// The announcement is the top banner (`notice-message` position 1, the placement of a GM's notice
/// the user saw; guessed for an announcement, which was never seen on the official server).
pub const AT_TOP: bool = true;

/// Whether a drop of `item` is announced: its quality is one of [`ANNOUNCED_QUALITIES`].
pub fn is_announced(item: &ItemDef) -> bool {
    ANNOUNCED_QUALITIES
        .iter()
        .any(|quality| i32::from(u8::from(*quality)) == item.gear.quality)
}

/// The text of the announcement that `character` found `item` (the item's name with its level, e.g.
/// "Dark Mamba (+1)"): Turkish, then English (guessed, K300 (1)).
pub fn drop_text(character: &str, item: &str) -> String {
    format!("{character} nadir bir eşya buldu: {item} / {character} found a rare item: {item}")
}

/// The banner for every clan socket that `character` found `item`; `None` when its drop is not
/// announced ([`is_announced`]).
pub fn drop_notice(character: &str, item: &ItemDef) -> Option<GmNotice> {
    is_announced(item).then(|| GmNotice {
        to: GmNoticeScope::Everyone,
        text: drop_text(character, &item.item.name),
        top: AT_TOP,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::Item;
    use ro_util::ItemId;

    fn def(name: &str, quality: i32) -> ItemDef {
        let mut def = ItemDef::from_item(Item {
            item_id: ItemId(119_101_201),
            extension_number: 23,
            name: name.to_owned(),
            kind: 11,
            slot: 0,
            race_code: 0,
            class_code: 8,
            required_level: 65,
            weight: 18,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 9000,
            countable: 0,
        });
        def.gear.quality = quality;
        def
    }

    /// Every quality of the item data of build 2026-12-17 (`ItemClass`: 0, 1, 2, 3, 5, 33, 34, 35,
    /// 36, 39, 42, 100), the enum's other members and values outside it: the unique qualities and
    /// the legendary and mythic ones above them (33 to 41) are announced; the ancient one (42, K310),
    /// the plain ones and the relics (100) are not.
    #[test]
    fn the_unique_qualities_and_those_above_them_are_announced() {
        let all = (-1..=5).chain(32..=43).chain(99..=101);
        let announced: Vec<i32> = all
            .filter(|quality| is_announced(&def("x", *quality)))
            .collect();
        assert_eq!(announced, [33, 34, 35, 36, 37, 38, 39, 40, 41]);
    }

    #[test]
    fn the_text_names_the_character_and_the_item_in_both_languages() {
        assert_eq!(
            drop_text("Aras", "Dark Mamba (+1)"),
            "Aras nadir bir eşya buldu: Dark Mamba (+1) / Aras found a rare item: Dark Mamba (+1)"
        );
    }

    #[test]
    fn a_unique_item_gives_the_top_banner_for_everyone() {
        assert_eq!(
            drop_notice("Aras", &def("Dark Mamba (+1)", 33)),
            Some(GmNotice {
                to: GmNoticeScope::Everyone,
                text: "Aras nadir bir eşya buldu: Dark Mamba (+1) / Aras found a rare item: \
                       Dark Mamba (+1)"
                    .to_owned(),
                top: true,
            })
        );
        assert_eq!(
            drop_notice("Aras", &def("Mythic Sickle (+1)", 39)),
            Some(GmNotice {
                to: GmNoticeScope::Everyone,
                text: "Aras nadir bir eşya buldu: Mythic Sickle (+1) / Aras found a rare item: \
                       Mythic Sickle (+1)"
                    .to_owned(),
                top: true,
            })
        );
        assert_eq!(drop_notice("Aras", &def("Relic (+1)", 100)), None);
        assert_eq!(drop_notice("Aras", &def("Basic Knife (+1)", 1)), None);
    }
}
