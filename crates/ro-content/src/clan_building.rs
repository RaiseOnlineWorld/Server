//! What a clan can build (`content.clan_building_type` and its four tables, Phase 6 Task 12b;
//! `docs/data/tables/clan_building_type.md`): what stands before a level, what it costs on each of the two
//! official servers, what its repair costs and what it gives.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::EExternalBonusTypes;
use ro_util::ItemId;

use crate::{ContentError, InvalidValue};

/// `cost_version`: whose official price list counts (K227 (3)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClanCostVersion {
    /// 1.
    Aarvad,
    /// 2.
    Galantis,
}

impl ClanCostVersion {
    /// Both lists.
    pub const ALL: [Self; 2] = [Self::Aarvad, Self::Galantis];

    /// The stored number.
    pub const fn code(self) -> i16 {
        match self {
            Self::Aarvad => 1,
            Self::Galantis => 2,
        }
    }

    /// The version with this number.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|version| version.code() == code)
    }
}

/// `effect_kind`: what a building level changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanEffect {
    /// 1000: members beside those of a clan without a Main Hall.
    MemberPlaces,
    /// 1001: the grade of the clan.
    Grade,
    /// Below 1000: a bonus of the members, or the places of the Warehouse.
    Bonus(EExternalBonusTypes),
}

impl ClanEffect {
    /// The effect with the stored number `kind`.
    pub fn from_code(kind: i16) -> Option<Self> {
        match kind {
            1000 => Some(Self::MemberPlaces),
            1001 => Some(Self::Grade),
            _ => {
                let kind = EExternalBonusTypes::try_from(u8::try_from(kind).ok()?).ok()?;
                Some(Self::Bonus(kind))
            }
        }
    }
}

/// A row of `content.clan_building_type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanBuildingType {
    /// `BuildNameProtean`.
    pub name_protean: String,
    /// `BuildNameLunaskar`.
    pub name_lunaskar: String,
    /// The highest level that has a price.
    pub maximum_level: i32,
}

/// What a level costs (`content.clan_building_level`, `content.clan_building_material`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClanBuildingPrice {
    /// Gold of the clan.
    pub gold: i64,
    /// Battle points of the clan.
    pub battle_points: i64,
    /// Blueprints out of the Warehouse.
    pub blueprints: i32,
    /// How long it takes.
    pub upgrade_seconds: i32,
    /// The materials of the level out of the Warehouse, with their pieces.
    pub materials: Vec<(ItemId, i32)>,
    /// The materials of a repair at this level. A building without any is never damaged: its effect is
    /// always on.
    pub repair: Vec<(ItemId, i32)>,
}

/// The rows of the five tables, a level named by building and level.
#[derive(Debug, Clone, Default)]
pub struct ClanBuildingRows {
    /// The buildings.
    pub types: Vec<(i32, ClanBuildingType)>,
    /// What stands before a level: the other building and its level.
    pub needs: Vec<(i32, i32, (i32, i32))>,
    /// The prices.
    pub prices: Vec<(ClanCostVersion, i32, i32, ClanBuildingPrice)>,
    /// The effects of a level, each the total at that level.
    pub effects: Vec<(i32, i32, ClanEffect, i32)>,
}

/// What a clan can build.
#[derive(Debug, Clone, Default)]
pub struct ClanBuildingTable {
    types: BTreeMap<i32, ClanBuildingType>,
    needs: BTreeMap<(i32, i32), Vec<(i32, i32)>>,
    prices: BTreeMap<(ClanCostVersion, i32, i32), ClanBuildingPrice>,
    effects: BTreeMap<(i32, i32), Vec<(ClanEffect, i32)>>,
    materials: BTreeMap<ClanCostVersion, BTreeSet<ItemId>>,
}

impl ClanBuildingTable {
    /// The table of `rows`.
    ///
    /// # Errors
    /// A level up to the highest one has no price in one of the two lists: it could be asked for and never
    /// built.
    pub fn new(rows: ClanBuildingRows) -> Result<Self, ContentError> {
        let mut table = Self {
            types: rows.types.into_iter().collect(),
            ..Self::default()
        };
        for (building, level, need) in rows.needs {
            table.needs.entry((building, level)).or_default().push(need);
        }
        for (building, level, effect, value) in rows.effects {
            let effects = table.effects.entry((building, level)).or_default();
            effects.push((effect, value));
        }
        for (version, building, level, price) in rows.prices {
            let used = price.materials.iter().chain(&price.repair);
            let materials = table.materials.entry(version).or_default();
            materials.extend(used.map(|(item, _)| *item));
            table.prices.insert((version, building, level), price);
        }
        for (building, kind) in &table.types {
            for (version, level) in ClanCostVersion::ALL
                .into_iter()
                .flat_map(|version| (1..=kind.maximum_level).map(move |level| (version, level)))
            {
                if !table.prices.contains_key(&(version, *building, level)) {
                    return Err(ContentError::InvalidValue {
                        table: "clan_building_level",
                        column: "level",
                        value: InvalidValue::Text(format!(
                            "building {building} level {level} has no price in version {}",
                            version.code()
                        )),
                    });
                }
            }
        }
        Ok(table)
    }

    /// The building with the number `building`.
    pub fn kind(&self, building: i32) -> Option<&ClanBuildingType> {
        self.types.get(&building)
    }

    /// The buildings by number.
    pub fn types(&self) -> impl Iterator<Item = (i32, &ClanBuildingType)> {
        self.types.iter().map(|(building, kind)| (*building, kind))
    }

    /// The other buildings, with their levels, that must stand before `level` of `building` is started.
    pub fn needs(&self, building: i32, level: i32) -> &[(i32, i32)] {
        self.needs
            .get(&(building, level))
            .map_or(&[], Vec::as_slice)
    }

    /// What `level` of `building` costs in the list `version`; `None`: it cannot be built.
    pub fn price(
        &self,
        version: ClanCostVersion,
        building: i32,
        level: i32,
    ) -> Option<&ClanBuildingPrice> {
        self.prices.get(&(version, building, level))
    }

    /// What a finished `level` of `building` gives.
    pub fn effects(&self, building: i32, level: i32) -> &[(ClanEffect, i32)] {
        self.effects
            .get(&(building, level))
            .map_or(&[], Vec::as_slice)
    }

    /// The value of `effect` at a finished `level` of `building`.
    pub fn effect(&self, building: i32, level: i32, effect: ClanEffect) -> Option<i32> {
        let mut effects = self.effects(building, level).iter();
        effects.find(|(e, _)| *e == effect).map(|(_, value)| *value)
    }

    /// Whether some level or repair of the list `version` uses `item`.
    pub fn uses(&self, version: ClanCostVersion, item: ItemId) -> bool {
        self.materials
            .get(&version)
            .is_some_and(|materials| materials.contains(&item))
    }

    /// Number of prices.
    pub fn len(&self) -> usize {
        self.prices.len()
    }

    /// Whether nothing can be built.
    pub fn is_empty(&self) -> bool {
        self.prices.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(priced: &[(ClanCostVersion, i32)]) -> ClanBuildingRows {
        let kind = ClanBuildingType {
            name_protean: "Library".to_owned(),
            name_lunaskar: "Sanctuary".to_owned(),
            maximum_level: 2,
        };
        let price = |level| ClanBuildingPrice {
            materials: vec![(ItemId(650_001_120), level)],
            ..ClanBuildingPrice::default()
        };
        let prices = priced
            .iter()
            .map(|(v, level)| (*v, 2, *level, price(*level)));
        ClanBuildingRows {
            types: vec![(2, kind)],
            prices: prices.collect(),
            ..ClanBuildingRows::default()
        }
    }

    #[test]
    fn a_level_without_a_price_is_refused() {
        use ClanCostVersion::{Aarvad, Galantis};
        let whole = [(Aarvad, 1), (Aarvad, 2), (Galantis, 1), (Galantis, 2)];
        let table = ClanBuildingTable::new(rows(&whole)).unwrap();
        assert_eq!(table.len(), 4);
        assert!(table.uses(Galantis, ItemId(650_001_120)));
        assert!(!table.uses(Galantis, ItemId(1)));
        let error = ClanBuildingTable::new(rows(&whole[..3])).unwrap_err();
        assert_eq!(
            error.to_string(),
            "content.clan_building_level.level: invalid value \
             \"building 2 level 2 has no price in version 2\""
        );
    }

    #[test]
    fn effect_numbers_are_the_clients_or_the_main_halls() {
        let kinds = [2, 47, 1000, 1001].map(ClanEffect::from_code);
        let expected = [
            ClanEffect::Bonus(EExternalBonusTypes::StrStat),
            ClanEffect::Bonus(EExternalBonusTypes::ClanBuildingItemSlot),
            ClanEffect::MemberPlaces,
            ClanEffect::Grade,
        ];
        assert_eq!(kinds, expected.map(Some));
        assert_eq!([-1, 53, 1002].map(ClanEffect::from_code), [None; 3]);
    }
}
