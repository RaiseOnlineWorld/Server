//! The official fishing values the client's level data does not carry (Phase 11 forum work package 4.4,
//! `docs/research/guide/forum-2026-12-29.md` Part 4 "Fishing"), laid over the imported rows by the loader
//! ([`apply`]). Values the forum states and the user did not overturn are applied with their source (K411, last
//! sentence: "fishing weights").
//!
//! | What | Source | Rule |
//! |---|---|---|
//! | the Elite rod catches every fish of Death Valley | forum F 20948 (2024-12-24, staff) | in an area that takes the Elite rod (`ItemLevel` 20), the fish of the tiers above the Elite rod's tier join its tier, so the Elite rod catches tier 4 too; the Legendary rod (40) still catches everything |
//! | the catch weights of Haddar and Hagard | forum F 31235 (2026-12-23, staff), F 20948 | [`HADDAR_HAGARD_WEIGHTS`] in the areas of [`HADDAR_HAGARD_LEVELS`] |
//! | the catch weights of Death Valley | forum F 31235 | [`DEATH_VALLEY_WEIGHTS`] in the areas of [`DEATH_VALLEY_LEVELS`]; Mystic Leviathan, Mussels and Scallops keep the client's (the guide gives no rate) |
//! | the experience of a Shrimp | forum F 31235 | [`SHRIMP_EXPERIENCE`] in place of the client's 50 |
//!
//! The Dorion and kingdom weights already equal the official ones (F 31235, F 20948): nothing changes there. A
//! fish is named by the object name of its asset (`…/Baliklar/Shrimp.Shrimp` is `Shrimp`), a level by the last
//! part of its path.

use super::{FISH_TIERS, Fish, FishingArea, FishingRod, TIER_FLOORS};

/// The object name of the Elite rod's asset (`MMOFishEquip'Elite_RodLevel5'`): the rod of Death Valley.
pub const ELITE_ROD: &str = "Elite_RodLevel5";

/// The levels of Haddar and Hagard, with their new versions.
pub const HADDAR_HAGARD_LEVELS: [&str; 4] = [
    "L_HaddarLighlands",
    "L_HaddarLighlandsNew",
    "L_HagardCastle",
    "L_HagardCastleNew",
];

/// The official weights of the Haddar and Hagard areas (F 31235, 2026-12-23): Lv1 Horse Mackerel; Lv2 Salmon,
/// Perch, Bonito; Lv3 Shrimp … Bluefin Tuna; Lv4 Squid … Lobster.
pub const HADDAR_HAGARD_WEIGHTS: [(&str, u32); 15] = [
    ("HorseMackerel", 8),
    ("Salmon", 14),
    ("Perch", 14),
    ("Bonito", 14),
    ("Shrimp", 12),
    ("ClownFish", 3),
    ("Flounder", 3),
    ("Catfish", 6),
    ("Skipjack", 4),
    ("Carp", 4),
    ("BluefinTuna", 3),
    ("Squid", 4),
    ("Cod", 2),
    ("Stingray", 2),
    ("Lobster", 1),
];

/// The level of Death Valley the server runs (`zone_definition` 6000, default level).
pub const DEATH_VALLEY_LEVELS: [&str; 1] = ["L_IsleOfConquest_Revize"];

/// The official weights of the Death Valley areas (F 31235, 2026-12-23).
pub const DEATH_VALLEY_WEIGHTS: [(&str, u32); 16] = [
    ("HorseMackerel", 4),
    ("Salmon", 5),
    ("Perch", 5),
    ("Bonito", 5),
    ("Shrimp", 15),
    ("Carp", 7),
    ("BluefinTuna", 5),
    ("Herring", 4),
    ("LostPearl", 5),
    ("NapoleonFish", 4),
    ("Rockfish", 4),
    ("Squid", 6),
    ("Cod", 3),
    ("Stingray", 4),
    ("Lobster", 3),
    ("captainsredbox", 3),
];

/// The fish whose experience the guide corrects, and the experience of one catch (F 31235: Shrimp 32, the client
/// 50).
pub const SHRIMP_EXPERIENCE: (&str, f32) = ("Shrimp", 32.0);

/// The object name of an asset path: the part after its last dot.
fn object_name(asset: &str) -> &str {
    asset.rsplit_once('.').map_or(asset, |(_, name)| name)
}

/// The last part of a level path.
fn level_name(level_path: &str) -> &str {
    level_path
        .rsplit_once('/')
        .map_or(level_path, |(_, name)| name)
}

/// The 0-based tier a rod of `level` catches up to ([`TIER_FLOORS`]).
fn top_tier(level: i32) -> usize {
    TIER_FLOORS.iter().filter(|floor| level >= **floor).count()
}

/// Lays the official values over the imported `fish`, `rods` and `areas` (`(level_path, area)`; see the module's
/// table).
pub fn apply(fish: &mut [Fish], rods: &[FishingRod], areas: &mut [(String, FishingArea)]) {
    for one in fish.iter_mut() {
        if object_name(&one.asset) == SHRIMP_EXPERIENCE.0 {
            one.experience = SHRIMP_EXPERIENCE.1;
        }
    }
    let elite = rods
        .iter()
        .find(|rod| object_name(&rod.asset) == ELITE_ROD)
        .map(|rod| (rod.asset.as_str(), top_tier(rod.level)));
    for (level_path, area) in areas.iter_mut() {
        let level = level_name(level_path);
        if HADDAR_HAGARD_LEVELS.contains(&level) {
            weigh(area, &HADDAR_HAGARD_WEIGHTS);
        }
        if DEATH_VALLEY_LEVELS.contains(&level) {
            weigh(area, &DEATH_VALLEY_WEIGHTS);
        }
        if let Some((asset, tier)) = elite
            && area.rods.iter().any(|rod| rod == asset)
        {
            lift_into(area, tier);
        }
    }
}

/// Gives every listed fish of `weights` its official weight, in every tier of `area`.
fn weigh(area: &mut FishingArea, weights: &[(&str, u32)]) {
    for (asset, count) in area.fish.iter_mut().flatten() {
        if let Some((_, weight)) = weights.iter().find(|(name, _)| *name == object_name(asset)) {
            *count = *weight;
        }
    }
}

/// Moves the fish of every tier above `tier` (0-based) into it, in their order.
fn lift_into(area: &mut FishingArea, tier: usize) {
    let mut lifted = Vec::new();
    for above in area.fish.iter_mut().skip(tier.saturating_add(1)) {
        lifted.append(above);
    }
    if let Some(list) = area.fish.get_mut(tier.min(FISH_TIERS.saturating_sub(1))) {
        list.append(&mut lifted);
    }
}

#[cfg(test)]
mod tests {
    use ro_util::ItemId;

    use super::*;

    const PATH: &str = "/Game/MMO/MMOObje/FishSystem/FishAsset";

    fn asset(name: &str) -> String {
        format!("{PATH}/Baliklar/{name}.{name}")
    }

    fn rod(name: &str, level: i32) -> FishingRod {
        FishingRod {
            asset: format!("{PATH}/{name}.{name}"),
            item: ItemId(1),
            level,
            minimum_wait_s: 1.0,
            maximum_wait_s: 2.0,
            speed_percent: 0.0,
            catch_percent: 0.0,
            experience_percent: 0.0,
        }
    }

    fn area(rods: &[&FishingRod], fish: [&[(&str, u32)]; 4]) -> FishingArea {
        let mut tiers: [Vec<(String, u32)>; FISH_TIERS] = Default::default();
        for (tier, list) in tiers.iter_mut().zip(fish) {
            *tier = list
                .iter()
                .map(|(name, count)| (asset(name), *count))
                .collect();
        }
        FishingArea {
            actor_name: "FishArea6".to_owned(),
            bait: None,
            maximum_players: 1,
            line: Vec::new(),
            volume: None,
            rods: rods.iter().map(|rod| rod.asset.clone()).collect(),
            fish: tiers,
        }
    }

    fn caught(area: &FishingArea, level: i32) -> Vec<(String, u32)> {
        area.catchable(level)
            .map(|(asset, count)| (object_name(asset).to_owned(), count))
            .collect()
    }

    fn list(fish: &[(&str, u32)]) -> Vec<(String, u32)> {
        fish.iter()
            .map(|(name, count)| ((*name).to_owned(), *count))
            .collect()
    }

    /// F 20948: the Elite rod (level 20) catches every fish of Death Valley, tier 4 included; F 31235: the
    /// weights of Death Valley.
    #[test]
    fn the_elite_rod_catches_every_death_valley_fish_at_the_official_weights() {
        let elite = rod(ELITE_ROD, 20);
        let legendary = rod("Legendary_Fishing_RodLevel5_0", 40);
        let rods = [elite.clone(), legendary.clone()];
        let tiers: [&[(&str, u32)]; 4] = [
            &[("HorseMackerel", 4)],
            &[("Salmon", 2), ("Shrimp", 25), ("Lobster", 3)],
            &[],
            &[("captainsredbox", 3), ("Mussels", 10)],
        ];
        let before = area(&[&elite, &legendary], tiers);
        assert_eq!(
            caught(&before, elite.level),
            list(&[
                ("HorseMackerel", 4),
                ("Salmon", 2),
                ("Shrimp", 25),
                ("Lobster", 3)
            ]),
            "vacuum guard: the client's Elite misses tier 4"
        );
        let mut areas = vec![(
            "/Game/Maps/DeathValley/L_IsleOfConquest_Revize".to_owned(),
            before,
        )];
        apply(&mut [], &rods, &mut areas);
        let after = &areas[0].1;
        let everything = list(&[
            ("HorseMackerel", 4),
            ("Salmon", 5),
            ("Shrimp", 15),
            ("Lobster", 3),
            ("captainsredbox", 3),
            ("Mussels", 10),
        ]);
        assert_eq!(caught(after, elite.level), everything);
        assert_eq!(caught(after, legendary.level), everything);
    }

    /// F 31235: the Haddar and Hagard weights; an area of another level and one without the Elite rod keep
    /// their own.
    #[test]
    fn haddar_and_hagard_take_the_official_weights_and_others_keep_theirs() {
        let unique = rod("Unique_RodLevel4", 30);
        let tiers: [&[(&str, u32)]; 4] = [
            &[("HorseMackerel", 8)],
            &[("Salmon", 14)],
            &[("Shrimp", 20), ("Skipjack", 5)],
            &[("Squid", 6), ("Lobster", 2)],
        ];
        let mut areas = vec![
            (
                "/Game/Maps/Haddar/L_HaddarLighlandsNew".to_owned(),
                area(&[&unique], tiers),
            ),
            (
                "/Game/Maps/Protean/L_ProteanKingdomNew".to_owned(),
                area(&[&unique], tiers),
            ),
        ];
        apply(&mut [], std::slice::from_ref(&unique), &mut areas);
        assert_eq!(
            caught(&areas[0].1, unique.level),
            list(&[
                ("HorseMackerel", 8),
                ("Salmon", 14),
                ("Shrimp", 12),
                ("Skipjack", 4),
                ("Squid", 4),
                ("Lobster", 1)
            ])
        );
        assert_eq!(
            caught(&areas[1].1, unique.level),
            list(&[
                ("HorseMackerel", 8),
                ("Salmon", 14),
                ("Shrimp", 20),
                ("Skipjack", 5),
                ("Squid", 6),
                ("Lobster", 2)
            ]),
            "another level keeps the client's"
        );
        assert_eq!(areas[1].1.fish[3].len(), 2, "no Elite rod: nothing lifted");
    }

    #[test]
    fn a_shrimp_teaches_32() {
        let fish = |name: &str, experience| Fish {
            asset: asset(name),
            item: ItemId(1),
            weight: 1,
            pull_seconds: 1.0,
            catch_percent: 50.0,
            experience,
        };
        let mut all = [fish("Shrimp", 50.0), fish("Carp", 448.0)];
        apply(&mut all, &[], &mut []);
        assert_eq!(all[0].experience, 32.0);
        assert_eq!(
            all[1].experience, 448.0,
            "vacuum guard: another fish keeps its own"
        );
    }
}
