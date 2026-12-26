//! The NetGUID cache of an instance: the server's `FNetGUIDCache` (UE 5.8.2
//! `Engine/Private/PackageMapClient.cpp`, `Engine/Classes/Engine/PackageMapClient.h`).
//!
//! NetGUIDs belong to the instance, as `UNetDriver::GuidCache` (fact `udp.netguid.scope =
//! instance`): every connection of an instance sees the same NetGUID for the same object, and the
//! values differ from session to session (`udp.netguid.values_session_dependent`), so they never
//! have to equal a capture's. Assignment follows `FNetGUIDCache::AssignNewNetGUID_Server`
//! (`PackageMapClient.cpp:3277-3302`): `CreateFromIndex(++NetworkGuidIndex[IsStatic], IsStatic)`, one
//! counter for static objects (resolved by path, odd NetGUIDs) and one for dynamic objects (spawned
//! by the server, even NetGUIDs). The counters sit behind [`NetGuidAllocator`] so tests can inject
//! the values (R-ARCH-8).
//!
//! The cache keeps, for every object that can be exported by path, what an export writes about it
//! (`UPackageMapClient::InternalWriteObject`, `PackageMapClient.cpp:896-1077`): its name, its outer,
//! whether the client may load it and its network checksum.

use std::collections::HashMap;

use ro_protocol::FString;
use ro_protocol::tables::ClassInfo;
pub use ro_protocol::ue::NetGuid;
use ro_protocol::ue::ObjectRef;

/// Deepest outer chain of an object path: `INTERNAL_LOAD_OBJECT_RECURSION_LIMIT`
/// (`PackageMapClient.cpp:54`); the client refuses deeper chains.
pub const MAX_OUTER_DEPTH: usize = ObjectRef::MAX_DEPTH;

/// Why the cache refused an assignment.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetGuidError {
    /// The counter of the engine allocator is exhausted.
    #[error("the {} NetGUID index space is exhausted", kind(*is_static))]
    Exhausted {
        /// Which counter.
        is_static: bool,
    },
    /// The allocator returned a NetGUID that is null, the default GUID, of the wrong kind or
    /// already assigned.
    #[error("the allocator returned NetGUID {guid}, which is not a new {} NetGUID", kind(*is_static))]
    BadAllocation {
        /// The value returned.
        guid: u64,
        /// The kind that was asked for.
        is_static: bool,
    },
    /// The NetGUID is not in the cache.
    #[error("NetGUID {guid} is not in the cache")]
    Unknown {
        /// The NetGUID.
        guid: u64,
    },
    /// An object path is deeper than [`MAX_OUTER_DEPTH`].
    #[error("the outer chain of `{name}` is deeper than {MAX_OUTER_DEPTH}")]
    TooDeep {
        /// The object name.
        name: String,
    },
    /// The class of an exported object has no network checksum for this build.
    #[error("class `{class}` has no network checksum in the build layer")]
    NoChecksum {
        /// The class name.
        class: &'static str,
    },
    /// The same path was registered before with another load policy or checksum.
    #[error("`{name}` is already registered with another load policy or checksum")]
    Conflict {
        /// The object name.
        name: String,
    },
}

fn kind(is_static: bool) -> &'static str {
    if is_static { "static" } else { "dynamic" }
}

/// Whether the client may load an exported object itself (`FNetGUIDCache::CanClientLoadObject`,
/// `PackageMapClient.cpp:854-893`); the export writes the opposite as `bNoLoad`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Load {
    /// An asset outside a map package (a class, an archetype, a package): the client loads it.
    Loadable,
    /// An object of a map package (the world, its levels and level actors) or of a dynamic object:
    /// the client waits for the map or the spawn and never loads it.
    NoLoad,
}

/// The network checksum an export carries: `FNetGUIDCache::GetNetworkChecksum`
/// (`PackageMapClient.cpp:4277-4288`), the class network checksum of the object if it is a class,
/// else of its class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkChecksum {
    /// The object is this class, or an instance (archetype, level actor, sub-object) of it: the
    /// class's checksum from the build layer ([`ClassInfo::checksum`]).
    Class(&'static ClassInfo),
    /// A package, world or level: their classes own no replicated property along the whole super
    /// chain, so the class checksum keeps the `UObject` start value 0 (`FClassNetCacheMgr::
    /// GetClassNetCache`, `CoreUObject/Private/UObject/CoreNet.cpp:181-184, 251-254`); every package,
    /// world and level export of the capture `zone-20261204-141121-multi` carries 0.
    NoReplicatedProperties,
}

impl NetworkChecksum {
    fn value(self) -> Result<u32, NetGuidError> {
        match self {
            Self::Class(class) => class
                .checksum
                .ok_or(NetGuidError::NoChecksum { class: class.name }),
            Self::NoReplicatedProperties => Ok(0),
        }
    }
}

/// A stably named object (`IsFullNameStableForNetworking`): its name and its outer chain up to
/// the package, as an export writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPath {
    /// `UObject::GetName()`; for a package its full name, for example `/Game/MMO/Blueprints/MMOHud`.
    pub name: String,
    /// The outer; `None` for a package.
    pub outer: Option<Box<ObjectPath>>,
    /// Whether the client may load it.
    pub load: Load,
    /// Its network checksum.
    pub checksum: NetworkChecksum,
}

impl ObjectPath {
    /// A package (no outer, checksum 0).
    pub fn package(name: &str, load: Load) -> Self {
        Self {
            name: name.to_owned(),
            outer: None,
            load,
            checksum: NetworkChecksum::NoReplicatedProperties,
        }
    }

    /// An object whose outer is `self`.
    pub fn child(self, name: &str, load: Load, checksum: NetworkChecksum) -> Self {
        Self {
            name: name.to_owned(),
            outer: Some(Box::new(self)),
            load,
            checksum,
        }
    }

    /// The names from the package down to this object: the registry key of a static object.
    fn key(&self) -> Result<Vec<String>, NetGuidError> {
        let mut names = vec![self.name.clone()];
        let mut outer = self.outer.as_deref();
        while let Some(path) = outer {
            if names.len() > MAX_OUTER_DEPTH {
                return Err(NetGuidError::TooDeep {
                    name: self.name.clone(),
                });
            }
            names.push(path.name.clone());
            outer = path.outer.as_deref();
        }
        names.reverse();
        Ok(names)
    }
}

/// What an export writes for an object with a path (`InternalWriteObject` with `bHasPath`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPath {
    /// The object name.
    pub name: FString,
    /// The outer's NetGUID; [`NetGuid::NULL`] for a package.
    pub outer: NetGuid,
    /// `bNoLoad`.
    pub no_load: bool,
    /// The network checksum.
    pub network_checksum: u32,
}

/// One object of the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheObject {
    /// The export of an object with a stable name; `None` for an object that is never exported
    /// by path (a spawned actor: `IsNameStableForNetworking` is false).
    pub path: Option<ExportPath>,
}

impl CacheObject {
    /// `bNoLoad` of the object: a dynamic object without a path is never loaded by the client.
    pub fn no_load(&self) -> bool {
        self.path.as_ref().is_none_or(|p| p.no_load)
    }
}

/// Where new NetGUIDs come from.
pub trait NetGuidAllocator: Send {
    /// A new NetGUID of the kind.
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError>;
}

/// The engine's two counters (`FNetGUIDCache::NetworkGuidIndex`, `PackageMapClient.h:310`):
/// `CreateFromIndex(++NetworkGuidIndex[IsStatic], IsStatic)`. The first static NetGUID is 3, the
/// first dynamic one 2.
#[derive(Debug, Clone, Default)]
pub struct EngineAllocator {
    dynamic: u64,
    static_: u64,
}

impl NetGuidAllocator for EngineAllocator {
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        let counter = if is_static {
            &mut self.static_
        } else {
            &mut self.dynamic
        };
        let next = counter
            .checked_add(1)
            .ok_or(NetGuidError::Exhausted { is_static })?;
        let guid =
            NetGuid::from_index(next, is_static).ok_or(NetGuidError::Exhausted { is_static })?;
        *counter = next;
        Ok(guid)
    }
}

/// The NetGUID cache of one instance.
pub struct NetGuidCache {
    allocator: Box<dyn NetGuidAllocator>,
    objects: HashMap<NetGuid, CacheObject>,
    statics: HashMap<Vec<String>, NetGuid>,
}

impl std::fmt::Debug for NetGuidCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetGuidCache")
            .field("objects", &self.objects.len())
            .field("statics", &self.statics.len())
            .finish_non_exhaustive()
    }
}

impl Default for NetGuidCache {
    fn default() -> Self {
        Self::new()
    }
}

impl NetGuidCache {
    /// A cache with the engine's counters.
    pub fn new() -> Self {
        Self::with_allocator(Box::new(EngineAllocator::default()))
    }

    /// A cache whose NetGUIDs come from `allocator`.
    pub fn with_allocator(allocator: Box<dyn NetGuidAllocator>) -> Self {
        Self {
            allocator,
            objects: HashMap::new(),
            statics: HashMap::new(),
        }
    }

    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        let guid = self.allocator.allocate(is_static)?;
        if !guid.is_valid()
            || guid.is_default()
            || guid.is_static() != is_static
            || self.objects.contains_key(&guid)
        {
            return Err(NetGuidError::BadAllocation {
                guid: guid.0,
                is_static,
            });
        }
        Ok(guid)
    }

    /// A new dynamic object without a stable name: a spawned actor.
    pub fn assign_dynamic(&mut self) -> Result<NetGuid, NetGuidError> {
        let guid = self.allocate(false)?;
        self.objects.insert(guid, CacheObject { path: None });
        Ok(guid)
    }

    /// A new stably named sub-object of a dynamic object (a default sub-object such as a component
    /// of a spawned actor): its full name is not stable, so it is dynamic, but it is exported by its
    /// name under `outer` and the client never loads it.
    pub fn assign_dynamic_subobject(
        &mut self,
        outer: NetGuid,
        name: &str,
        checksum: NetworkChecksum,
    ) -> Result<NetGuid, NetGuidError> {
        if !self.objects.contains_key(&outer) {
            return Err(NetGuidError::Unknown { guid: outer.0 });
        }
        let network_checksum = checksum.value()?;
        let guid = self.allocate(false)?;
        self.objects.insert(
            guid,
            CacheObject {
                path: Some(ExportPath {
                    name: FString::new(name),
                    outer,
                    no_load: true,
                    network_checksum,
                }),
            },
        );
        Ok(guid)
    }

    /// The NetGUID of a static object, assigned on first use: the object first, then the outers
    /// that are not yet known, in the order `InternalWriteObject` assigns them when it writes the
    /// export. A path registered before returns its NetGUID.
    pub fn assign_static(&mut self, path: &ObjectPath) -> Result<NetGuid, NetGuidError> {
        self.assign_static_at(path, 0)
    }

    fn assign_static_at(
        &mut self,
        path: &ObjectPath,
        depth: usize,
    ) -> Result<NetGuid, NetGuidError> {
        if depth > MAX_OUTER_DEPTH {
            return Err(NetGuidError::TooDeep {
                name: path.name.clone(),
            });
        }
        let key = path.key()?;
        let network_checksum = path.checksum.value()?;
        let no_load = path.load == Load::NoLoad;
        if let Some(guid) = self.statics.get(&key).copied() {
            let same = self
                .objects
                .get(&guid)
                .and_then(|o| o.path.as_ref())
                .is_some_and(|p| p.no_load == no_load && p.network_checksum == network_checksum);
            return if same {
                Ok(guid)
            } else {
                Err(NetGuidError::Conflict {
                    name: path.name.clone(),
                })
            };
        }
        let guid = self.allocate(true)?;
        // Reserve the NetGUID before the outers take theirs.
        self.objects.insert(guid, CacheObject { path: None });
        self.statics.insert(key.clone(), guid);
        let outer = match path.outer.as_deref() {
            Some(outer) => match self.assign_static_at(outer, depth + 1) {
                Ok(outer) => outer,
                Err(e) => {
                    self.objects.remove(&guid);
                    self.statics.remove(&key);
                    return Err(e);
                }
            },
            None => NetGuid::NULL,
        };
        self.objects.insert(
            guid,
            CacheObject {
                path: Some(ExportPath {
                    name: FString::new(&path.name),
                    outer,
                    no_load,
                    network_checksum,
                }),
            },
        );
        Ok(guid)
    }

    /// The NetGUID of a static object registered before.
    pub fn find_static(&self, path: &ObjectPath) -> Option<NetGuid> {
        self.statics.get(&path.key().ok()?).copied()
    }

    /// The object of a NetGUID.
    pub fn lookup(&self, guid: NetGuid) -> Option<&CacheObject> {
        self.objects.get(&guid)
    }

    /// Forgets a dynamic object (its actor was destroyed) and every dynamic sub-object under it.
    /// Static objects stay for the life of the instance, as in the engine's cache. A sub-object is
    /// found by the outer of its path, so only stably named sub-objects
    /// ([`assign_dynamic_subobject`](Self::assign_dynamic_subobject)) go with their actor; a dynamic
    /// object without a path is not linked to any actor and stays until it is removed by its own
    /// NetGUID. Returns the NetGUIDs removed, for `ConnectionPackageMap::forget` on each connection.
    #[must_use = "every connection forgets the removed NetGUIDs (`ConnectionPackageMap::forget`)"]
    pub fn remove_dynamic(&mut self, guid: NetGuid) -> Vec<NetGuid> {
        let mut removed = Vec::new();
        if !guid.is_dynamic() || self.objects.remove(&guid).is_none() {
            return removed;
        }
        removed.push(guid);
        let mut at = 0;
        while let Some(outer) = removed.get(at).copied() {
            let children: Vec<NetGuid> = self
                .objects
                .iter()
                .filter(|(g, o)| {
                    g.is_dynamic() && o.path.as_ref().is_some_and(|p| p.outer == outer)
                })
                .map(|(g, _)| *g)
                .collect();
            for child in children {
                self.objects.remove(&child);
                removed.push(child);
            }
            at += 1;
        }
        removed
    }

    /// Number of objects in the cache.
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}
