//! Catalog enums for the extractors that convert an enum member of the client data into its integer
//! (naming standard N-19): `EQuestAreaType::EnemyPlayerKillArea`, the Blueprint spelling
//! `Enum_BehaviorType::NewEnumerator4`, or `EInterpCurveMode::CIM_CurveUser`.
//!
//! The files are embedded when the tool is built, the same way the generated enums of `ro-protocol`
//! are fixed at build time: an import never depends on the working directory, and a changed catalog
//! needs a rebuild (cargo tracks the embedded files). Embedded: every file of the game module
//! (`rise/*.toml`), the Blueprint enums (`blueprint.toml`) and the engine modules an extractor names
//! (`ENGINE_FILES`); the catalog is parsed once per process ([`EnumCatalog::get`]).
//!
//! A member is found by its catalog `name`, by its `client_name` (the `NewEnumeratorN` names of the
//! Blueprint enums, which the client data writes), or, for catalog enums whose members are written
//! without the enum prefix (`CIM_Linear`), by `<enum>::<member>`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use super::Node;
use crate::error::ImportError;
use crate::value::Scalar;

/// The embedded files outside `rise/`: the Blueprint enums and the engine modules the extractors
/// name (EInterpCurveMode in CoreUObject, EWorldMapPoiLayer in WorldMapSystem).
const OTHER_FILES: [(&str, &str); 3] = [
    (
        "blueprint.toml",
        include_str!("../../../../catalog/enums/blueprint.toml"),
    ),
    (
        "engine/CoreUObject.toml",
        include_str!("../../../../catalog/enums/engine/CoreUObject.toml"),
    ),
    (
        "engine/WorldMapSystem.toml",
        include_str!("../../../../catalog/enums/engine/WorldMapSystem.toml"),
    ),
];

/// The embedded files of the game module, by their path below `catalog/enums`.
const FILES: [(&str, &str); 11] = [
    (
        "rise/character.toml",
        include_str!("../../../../catalog/enums/rise/character.toml"),
    ),
    (
        "rise/client.toml",
        include_str!("../../../../catalog/enums/rise/client.toml"),
    ),
    (
        "rise/combat_skill.toml",
        include_str!("../../../../catalog/enums/rise/combat_skill.toml"),
    ),
    (
        "rise/event.toml",
        include_str!("../../../../catalog/enums/rise/event.toml"),
    ),
    (
        "rise/item.toml",
        include_str!("../../../../catalog/enums/rise/item.toml"),
    ),
    (
        "rise/npc_world.toml",
        include_str!("../../../../catalog/enums/rise/npc_world.toml"),
    ),
    (
        "rise/quest.toml",
        include_str!("../../../../catalog/enums/rise/quest.toml"),
    ),
    (
        "rise/shop_errors.toml",
        include_str!("../../../../catalog/enums/rise/shop_errors.toml"),
    ),
    (
        "rise/social.toml",
        include_str!("../../../../catalog/enums/rise/social.toml"),
    ),
    (
        "rise/system.toml",
        include_str!("../../../../catalog/enums/rise/system.toml"),
    ),
    (
        "rise/trade_economy.toml",
        include_str!("../../../../catalog/enums/rise/trade_economy.toml"),
    ),
];

#[derive(Deserialize)]
struct File {
    #[serde(default, rename = "enum")]
    enums: Vec<Enum>,
}

#[derive(Deserialize)]
struct Enum {
    name: String,
    values: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    name: String,
    #[serde(default)]
    client_name: Option<String>,
    value: i64,
}

/// Enum name to the spellings of its members (`E::M`) to value.
#[derive(Debug, Clone, Default)]
pub struct EnumCatalog {
    enums: BTreeMap<String, BTreeMap<String, i64>>,
}

static CATALOG: OnceLock<Result<EnumCatalog, String>> = OnceLock::new();

impl EnumCatalog {
    /// The enums of all embedded files, parsed on first use. An error names a catalog file that
    /// cannot be read, or an enum that is defined twice.
    pub fn get() -> Result<&'static Self, String> {
        CATALOG
            .get_or_init(|| Self::parse(FILES.iter().chain(&OTHER_FILES)))
            .as_ref()
            .map_err(Clone::clone)
    }

    fn parse<'a>(files: impl Iterator<Item = &'a (&'a str, &'a str)>) -> Result<Self, String> {
        let mut catalog = Self::default();
        for (path, text) in files {
            let file: File = toml::from_str(text).map_err(|e| format!("catalog {path}: {e}"))?;
            for e in file.enums {
                let mut members = BTreeMap::new();
                for m in e.values {
                    // a member the catalog writes without the prefix is found as `<enum>::<member>`
                    if !m.name.contains("::") {
                        members.insert(format!("{}::{}", e.name, m.name), m.value);
                    }
                    if let Some(client) = m.client_name {
                        members.insert(client, m.value);
                    }
                    members.insert(m.name, m.value);
                }
                if catalog.enums.insert(e.name.clone(), members).is_some() {
                    return Err(format!("catalog {path}: enum {} is defined twice", e.name));
                }
            }
        }
        Ok(catalog)
    }

    /// Whether `value` is the value of a member of `enum_name`; an error for an unknown enum.
    pub fn has_value(&self, enum_name: &str, value: i64) -> Result<bool, String> {
        self.enums
            .get(enum_name)
            .map(|members| members.values().any(|v| *v == value))
            .ok_or_else(|| format!("enum {enum_name} is not in the catalog"))
    }

    /// The value of `member`, written `<enum>::<member>`, which must be a member of `enum_name`. The
    /// error says what is wrong: another enum's prefix, an unknown enum, or an unknown member.
    pub fn value(&self, enum_name: &str, member: &str) -> Result<i64, String> {
        let prefixed = member
            .strip_prefix(enum_name)
            .is_some_and(|rest| rest.starts_with("::"));
        if !prefixed {
            return Err(format!(
                "`{member}` is not a member name of enum {enum_name} (expected `{enum_name}::...`)"
            ));
        }
        let members = self
            .enums
            .get(enum_name)
            .ok_or_else(|| format!("enum {enum_name} is not in the catalog"))?;
        members
            .get(member)
            .copied()
            .ok_or_else(|| format!("`{member}` is not a member of the catalog enum {enum_name}"))
    }
}

/// The value of the enum member that `node` holds as a string (`E::M`), as an integer scalar. Marks the
/// node as read. A non-string, an unknown member or a catalog error is a row error at the node.
pub(crate) fn enum_scalar(node: &Node, enum_name: &str) -> Result<Scalar, ImportError> {
    let Scalar::Text(member) = node.scalar()? else {
        return Err(node.error(format!("expected a member of enum {enum_name} as a string")));
    };
    let catalog = EnumCatalog::get().map_err(|e| node.error(e))?;
    catalog
        .value(enum_name, &member)
        .map(Scalar::integer)
        .map_err(|e| node.error(e))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use std::fs;
    use std::path::Path;

    use super::{EnumCatalog, FILES, OTHER_FILES};

    #[test]
    fn the_embedded_files_are_exactly_the_rise_catalog_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/enums");
        let mut on_disk: Vec<String> = fs::read_dir(dir.join("rise"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".toml"))
            .map(|name| format!("rise/{name}"))
            .collect();
        on_disk.sort();
        let embedded: Vec<&str> = FILES.iter().map(|(path, _)| *path).collect();
        assert_eq!(embedded, on_disk);
        for (path, text) in FILES.iter().chain(&OTHER_FILES) {
            assert_eq!(fs::read_to_string(dir.join(path)).unwrap(), *text, "{path}");
        }
    }

    #[test]
    fn member_names_give_their_catalog_values() {
        let catalog = EnumCatalog::get().unwrap();
        assert_eq!(
            catalog
                .value("EQuestAreaType", "EQuestAreaType::EnemyPlayerKillArea")
                .unwrap(),
            1
        );
        assert_eq!(catalog.value("Nation", "Nation::ELMORAD").unwrap(), 2);
        assert_eq!(
            catalog
                .value("EPlayerClass", "EPlayerClass::ProteanPaladin")
                .unwrap(),
            212
        );
        assert_eq!(
            catalog
                .value("EPremiumType", "EPremiumType::CraftPremium")
                .unwrap(),
            6
        );
    }

    #[test]
    fn a_wrong_prefix_an_unknown_member_or_enum_is_an_error() {
        let catalog = EnumCatalog::get().unwrap();
        let wrong_prefix = catalog
            .value("Nation", "EPlayerClass::Warrior")
            .unwrap_err();
        assert!(wrong_prefix.contains("Nation::"), "{wrong_prefix}");
        // `NationX::A` starts with `Nation` but is no member name of it
        assert!(catalog.value("Nation", "NationX::A").is_err());
        let unknown = catalog.value("Nation", "Nation::MARS").unwrap_err();
        assert!(unknown.contains("Nation::MARS"), "{unknown}");
        let no_enum = catalog.value("ENoSuchEnum", "ENoSuchEnum::A").unwrap_err();
        assert!(no_enum.contains("not in the catalog"), "{no_enum}");
    }

    #[test]
    fn client_names_and_bare_names_give_their_values() {
        let catalog = EnumCatalog::get().unwrap();
        // Blueprint enum: the client data writes NewEnumeratorN (catalog client_name)
        let behavior = |m: &str| catalog.value("Enum_BehaviorType", m).unwrap();
        assert_eq!(behavior("Enum_BehaviorType::NewEnumerator4"), 5);
        assert_eq!(behavior("Enum_BehaviorType::NewEnumerator5"), 4);
        assert_eq!(behavior("Enum_BehaviorType::AttackMelee"), 5);
        assert_eq!(
            catalog
                .value("EWorldMapPoiLayer", "EWorldMapPoiLayer::Gate")
                .unwrap(),
            5
        );
        // the catalog writes this enum's members without a prefix
        assert_eq!(
            catalog
                .value("EInterpCurveMode", "EInterpCurveMode::CIM_CurveUser")
                .unwrap(),
            3
        );
        // the prefix is still required
        assert!(catalog.value("EInterpCurveMode", "CIM_CurveUser").is_err());
        assert!(catalog.value("Nation", "Nation::Nation::KARUS").is_err());
    }

    #[test]
    fn an_enum_defined_twice_is_an_error() {
        let file = "[[enum]]\nname = \"E\"\nvalues = [{ name = \"E::A\", value = 0 }]\n";
        let error = EnumCatalog::parse([("a.toml", file), ("b.toml", file)].iter()).unwrap_err();
        assert!(error.contains("defined twice"), "{error}");
    }
}
