//! The anvil an upgrade request names (Phase 4 Task 26, K197): one of the level's anvils
//! (`content.map_anvil`), the stably named actors `ShowAnvilFx` names.
//!
//! The server never opens an anvil. The client names the one it selected by its path under the
//! persistent level, or by the NetGUID the server gave it, and the server names it to the observers by
//! that static NetGUID, exported like the official server's (`DorionAnvil_2` under the persistent level,
//! class checksum `0x295E1466`, `docs/phase-4/re-upgrade.md`).
//!
//! **Never trusted** (R-PROTO-7): a reference counts only when it names an actor of the persistent
//! level whose name is an anvil of the table, with the class's checksum if it sends one. So the names
//! the cache takes are bounded by the table.

use ro_content::Anvil;
use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
use ro_net_ue::{NetGuid, NetGuidCache};
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;

use super::level_actors::resolve;

/// The anvil of `anvils` that `reference` names in the persistent level `level` (whose path is
/// `level_path`), with its NetGUID; `None` for anything else.
pub(crate) fn of_request(
    cache: &mut NetGuidCache,
    (level, level_path): (NetGuid, &ObjectPath),
    anvils: &[Anvil],
    reference: &ObjectRef,
) -> Option<(usize, NetGuid)> {
    let class = &udp::BP_ANVIL_C;
    let name = if let Some(known) = resolve(cache, reference, 0) {
        let object = cache.lookup(known)?.path.as_ref()?;
        if object.outer != level || class.checksum != Some(object.network_checksum) {
            return None;
        }
        object.name.to_text().ok()?
    } else {
        let path = reference.export.as_ref()?.path.as_ref()?;
        if resolve(cache, &path.outer, 0)? != level
            || path
                .network_checksum
                .is_some_and(|sum| class.checksum != Some(sum))
        {
            return None;
        }
        path.name.to_text().ok()?
    };
    let index = anvils.iter().position(|anvil| anvil.actor_name == name)?;
    let anvil = level_path
        .clone()
        .child(&name, Load::NoLoad, NetworkChecksum::Class(class));
    let guid = cache.assign_static(&anvil).ok()?;
    Some((index, guid))
}

#[cfg(test)]
mod tests {
    use super::of_request;
    use glam::Vec3;
    use ro_content::Anvil;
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
            let anvils = ["DorionAnvil_2", "DorionAnvil_5"]
                .map(|name| Anvil {
                    actor_name: name.to_owned(),
                    location_cm: Vec3::ZERO,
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
        assert_eq!(level.named("DorionAnvil_5").map(|(i, _)| i), Some(1));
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
