//! The anvil an upgrade request names (Phase 4 Task 26, K197): one of the level's anvils
//! (`content.map_anvil`), the stably named actors `ShowAnvilFx` names.
//!
//! The server never opens an anvil. The client names the one it selected by its path, or by the
//! NetGUID the server gave it, and the server names it to the observers by that static NetGUID,
//! exported like the official server's (`DorionAnvil_2` under the persistent level, class checksum
//! `0x295E1466`, `docs/phase-4/re-upgrade.md`).
//!
//! **An anvil in a World Partition cell** (K297): client 17.0.0 cooks L_Dorion as a World Partition
//! level and stores `DorionAnvil_2` in one of its cells (the table's `cell`, from the package of the
//! level export v7). The anvil exists on that client only under the cell's persistent level,
//! `<level>/_Generated_/<cell>`, the level's world, `PersistentLevel`, so the server names it there
//! ([`path_of`]) and counts a request only under that cell. The wire form is **guessed** until an
//! official 17.0.0 anvil upgrade is recorded (`docs/phase-3/guessed-values.md`).
//!
//! **Never trusted** (R-PROTO-7): a reference counts only when it names an anvil of the table where
//! the table places it (the level's own persistent level, or its cell), with the class's checksum if
//! it sends one, or the NetGUID the server gave that anvil. So the names the cache takes are those of
//! the table.

use ro_content::Anvil;
use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;

use super::level_actors::{cell_level, cell_named, resolve};

/// The anvil of `anvils` that `reference` names in the zone's level `level` (whose persistent level
/// is `level_path`), with its NetGUID; `None` for anything else.
pub(crate) fn of_request(
    cache: &mut NetGuidCache,
    (level, level_path): (NetGuid, &ObjectPath),
    anvils: &[Anvil],
    reference: &ObjectRef,
) -> Option<(usize, NetGuid)> {
    if let Some(known) = resolve(cache, reference, 0) {
        // An object the cache knows counts only as the one the server gave an anvil.
        return anvils
            .iter()
            .position(|anvil| cache.find_static(&path_of(level_path, anvil)) == Some(known))
            .map(|index| (index, known));
    }
    let path = reference.export.as_ref()?.path.as_ref()?;
    if path
        .network_checksum
        .is_some_and(|sum| udp::BP_ANVIL_C.checksum != Some(sum))
    {
        return None;
    }
    let name = path.name.to_text().ok()?;
    let index = anvils.iter().position(|anvil| anvil.actor_name == name)?;
    let anvil = anvils.get(index)?;
    let in_place = match &anvil.cell {
        None => resolve(cache, &path.outer, 0) == Some(level),
        Some(cell) => cell_named(level_path, &path.outer).as_deref() == Some(cell.as_str()),
    };
    if !in_place {
        return None;
    }
    let guid = cache.assign_static(&path_of(level_path, anvil)).ok()?;
    Some((index, guid))
}

/// The path the server names `anvil` of the level whose persistent level is `level_path` by: under
/// that persistent level, or under its cell's (K297).
fn path_of(level_path: &ObjectPath, anvil: &Anvil) -> ObjectPath {
    let level = match &anvil.cell {
        Some(cell) => cell_level(level_path, cell),
        None => level_path.clone(),
    };
    level.child(
        &anvil.actor_name,
        Load::NoLoad,
        NetworkChecksum::Class(&udp::BP_ANVIL_C),
    )
}

#[cfg(test)]
mod tests {
    use super::of_request;
    use glam::Vec3;
    use ro_content::Anvil;
    use ro_net_ue::netguid::ExportPath;
    use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
    use ro_net_ue::{NetGuid, NetGuidCache};
    use ro_protocol::FString;
    use ro_protocol::udp;
    use ro_protocol::ue::{ObjectExport, ObjectPath as WirePath, ObjectRef};

    const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";

    fn level_path() -> ObjectPath {
        ["L_Dorion", "PersistentLevel"]
            .into_iter()
            .fold(ObjectPath::package(LEVEL, Load::NoLoad), |outer, name| {
                outer.child(name, Load::NoLoad, NetworkChecksum::NoReplicatedProperties)
            })
    }

    /// The reference a client that knows no NetGUID of the object writes.
    fn by_path(outer: ObjectRef, name: &str, network_checksum: Option<u32>) -> ObjectRef {
        ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: 0b001 | (u8::from(network_checksum.is_some()) << 2),
                path: Some(WirePath {
                    outer,
                    name: FString::new(name),
                    network_checksum,
                }),
            })),
        }
    }

    struct Level {
        cache: NetGuidCache,
        level: NetGuid,
        anvils: Vec<Anvil>,
    }

    impl Level {
        fn new() -> Self {
            let mut cache = NetGuidCache::new();
            let level = cache.assign_static(&level_path()).unwrap();
            // DorionAnvil_5 is stored in a World Partition cell of the level (K297).
            let anvils = [("DorionAnvil_2", None), ("DorionAnvil_5", Some(CELL))]
                .map(|(name, cell)| Anvil {
                    actor_name: name.to_owned(),
                    location_cm: Vec3::ZERO,
                    cell: cell.map(str::to_owned),
                })
                .to_vec();
            Self {
                cache,
                level,
                anvils,
            }
        }

        fn of(&mut self, reference: &ObjectRef) -> Option<(usize, NetGuid)> {
            of_request(
                &mut self.cache,
                (self.level, &level_path()),
                &self.anvils,
                reference,
            )
        }

        fn named(&mut self, name: &str) -> Option<(usize, NetGuid)> {
            let reference = by_path(ObjectRef::new(self.level.0), name, None);
            self.of(&reference)
        }
    }

    #[test]
    fn an_anvil_of_the_table_gets_one_exported_static_net_guid() {
        let mut level = Level::new();
        let outer = by_path(
            by_path(by_path(ObjectRef::new(0), LEVEL, None), "L_Dorion", None),
            "PersistentLevel",
            Some(0),
        );
        let (index, first) = level
            .of(&by_path(outer, "DorionAnvil_2", udp::BP_ANVIL_C.checksum))
            .unwrap();
        assert_eq!(index, 0);
        assert!(first.is_static());
        let object = level.cache.lookup(first).unwrap().path.clone().unwrap();
        assert_eq!(
            (
                object.name.to_text().unwrap(),
                object.outer,
                object.no_load,
                object.network_checksum
            ),
            ("DorionAnvil_2".to_owned(), level.level, true, 0x295E_1466)
        );
        // The next request names it by path again, or by the NetGUID the effect carried.
        assert_eq!(level.named("DorionAnvil_2"), Some((0, first)));
        assert_eq!(level.of(&ObjectRef::new(first.0)), Some((0, first)));
    }

    /// A cell name of the form the 17.0.0 client gives Dorion's World Partition cells (one of the
    /// packages it names in `ServerUpdateLevelVisibility`); the table holds the real one (K297).
    const CELL: &str = "CQ9638SQU9EVWAMYF7597TGU7";

    /// The persistent level of the world `world` in `package`, as a client names it by path.
    fn persistent_level_in(package: &str, world: &str) -> ObjectRef {
        [package, world, "PersistentLevel"]
            .into_iter()
            .fold(ObjectRef::new(0), |outer, name| by_path(outer, name, None))
    }

    /// The names of the static object `guid` and its outers, package first.
    fn names(cache: &NetGuidCache, guid: NetGuid) -> Vec<String> {
        let mut names = Vec::new();
        let mut at = guid;
        while at.is_valid() {
            let path: &ExportPath = cache.lookup(at).unwrap().path.as_ref().unwrap();
            names.push(path.name.to_text().unwrap());
            at = path.outer;
        }
        names.reverse();
        names
    }

    /// K297: an anvil the table stores in a World Partition cell is named under the cell's persistent
    /// level, `/Game/Maps/Dorion/L_Dorion/_Generated_/<cell>`, by the client and by the server, which
    /// gives it one static NetGUID there.
    #[test]
    fn an_anvil_in_a_cell_is_named_under_its_cell() {
        let mut level = Level::new();
        let cell = format!("{LEVEL}/_Generated_/{CELL}");
        let in_cell = |name: &str, checksum: Option<u32>| {
            by_path(persistent_level_in(&cell, "L_Dorion"), name, checksum)
        };
        let (index, guid) = level
            .of(&in_cell("DorionAnvil_5", udp::BP_ANVIL_C.checksum))
            .unwrap();
        assert_eq!(index, 1);
        assert!(guid.is_static());
        assert_eq!(
            names(&level.cache, guid),
            [
                cell.as_str(),
                "L_Dorion",
                "PersistentLevel",
                "DorionAnvil_5"
            ]
        );
        let object = level.cache.lookup(guid).unwrap().path.clone().unwrap();
        assert_eq!(
            (object.no_load, object.network_checksum),
            (true, 0x295E_1466)
        );
        // Again by path, by the NetGUID the effect carried, or by path under the cell's NetGUID.
        assert_eq!(level.of(&in_cell("DorionAnvil_5", None)), Some((1, guid)));
        assert_eq!(level.of(&ObjectRef::new(guid.0)), Some((1, guid)));
        let cell_level = ObjectRef::new(object.outer.0);
        assert_eq!(
            level.of(&by_path(cell_level, "DorionAnvil_5", None)),
            Some((1, guid))
        );
    }

    /// K297: an anvil counts only where the table stores it: the cell anvil neither under the level's
    /// own persistent level nor under another cell, the level's own anvil not under a cell; and nothing
    /// that is not the level's cell's persistent level.
    #[test]
    fn an_anvil_counts_only_where_the_table_stores_it() {
        let mut level = Level::new();
        let cell = format!("{LEVEL}/_Generated_/{CELL}");
        let known = level.cache.len();
        let five = |outer: ObjectRef| by_path(outer, "DorionAnvil_5", None);
        let level_of = |world: &str, persistent: &str| {
            by_path(
                by_path(by_path(ObjectRef::new(0), &cell, None), world, None),
                persistent,
                None,
            )
        };
        let under_guid = by_path(ObjectRef::new(level.level.0), &cell, None);
        let other_cell = format!("{LEVEL}/_Generated_/088U7I6EUULODPGVOJPRYNWBI");
        for reference in [
            five(ObjectRef::new(level.level.0)),
            five(persistent_level_in(LEVEL, "L_Dorion")),
            five(persistent_level_in(&other_cell, "L_Dorion")),
            by_path(
                persistent_level_in(&cell, "L_Dorion"),
                "DorionAnvil_2",
                None,
            ),
            by_path(persistent_level_in(&cell, "L_Dorion"), "Invented_1", None),
            by_path(
                persistent_level_in(&cell, "L_Dorion"),
                "DorionAnvil_5",
                Some(1),
            ),
            five(persistent_level_in(
                &format!("/Game/Maps/Lunaskar/L_Lunaskar/_Generated_/{CELL}"),
                "L_Dorion",
            )),
            five(persistent_level_in(
                &format!("{LEVEL}2/_Generated_/{CELL}"),
                "L_Dorion",
            )),
            five(persistent_level_in(
                &format!("{LEVEL}/_Generated_/"),
                "L_Dorion",
            )),
            five(persistent_level_in(
                &format!("{LEVEL}/_Generated_/{CELL}/B"),
                "L_Dorion",
            )),
            five(persistent_level_in(&format!("{LEVEL}/{CELL}"), "L_Dorion")),
            five(persistent_level_in(&cell, "L_Other")),
            five(level_of("L_Dorion", "Sublevel")),
            five(by_path(
                by_path(under_guid, "L_Dorion", None),
                "PersistentLevel",
                None,
            )),
            five(by_path(ObjectRef::new(0), &cell, None)),
        ] {
            assert_eq!(level.of(&reference), None, "{reference:?}");
        }
        assert_eq!(level.cache.len(), known, "nothing was registered");
    }

    #[test]
    fn a_reference_to_anything_else_is_no_anvil_and_takes_no_net_guid() {
        let mut level = Level::new();
        let npc = level
            .cache
            .assign_static(&level_path().child(
                "NPC_C_1",
                Load::NoLoad,
                NetworkChecksum::Class(&udp::NPC_C),
            ))
            .unwrap();
        let known = level.cache.len();
        let at_level = ObjectRef::new(level.level.0);
        for reference in [
            ObjectRef::new(0),
            ObjectRef::new(npc.0),
            ObjectRef::new(level.level.0),
            ObjectRef::new(999_999),
            by_path(at_level.clone(), "NPC_C_1", None),
            by_path(ObjectRef::new(npc.0), "DorionAnvil_2", None),
            by_path(at_level.clone(), "DorionAnvil_2", Some(1)),
            by_path(at_level.clone(), "Invented_1", None),
            by_path(at_level, "", None),
        ] {
            assert_eq!(level.of(&reference), None, "{reference:?}");
        }
        assert_eq!(level.cache.len(), known, "nothing was registered");
    }
}
