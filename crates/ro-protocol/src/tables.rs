//! Types of the generated tables of replicated classes and RPCs.

use crate::Dir;

/// One replicated field of a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepFieldInfo {
    /// RepLayout handle; `None` when the build layer has none.
    pub handle: Option<u16>,
    /// Property name in the client.
    pub name: &'static str,
    /// The catalog type, for example `enum:ENetRole`.
    pub ty: &'static str,
    /// Width on the wire of an integer or enum, if the catalog gives one.
    pub bits: Option<u8>,
    /// The replication condition in the catalog's spelling, for example `owner_only`.
    pub cond: Option<&'static str>,
    /// Whether the field has a property codec: its type has a wire form in a property tape and it
    /// has a handle.
    pub has_codec: bool,
}

/// A replicated class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassInfo {
    /// Class name in the client.
    pub name: &'static str,
    /// Object path of the class.
    pub path: &'static str,
    /// Network checksum of the class export, if known for this build.
    pub checksum: Option<u32>,
    /// Entries in the class net cache, if known for this build.
    pub net_field_count: Option<u16>,
    /// The replicated fields.
    pub fields: &'static [RepFieldInfo],
}

impl ClassInfo {
    /// Position of the field with this name in [`fields`](Self::fields).
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.name == name)
    }
}

/// Where an RPC runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcKind {
    /// Called by the owning client, runs on the server.
    Server,
    /// Called by the server, runs on the owning client.
    Client,
    /// Called by the server, runs on every client that has the actor.
    Multicast,
}

/// An RPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RpcInfo {
    /// The class it is called on.
    pub class: &'static str,
    /// Function name.
    pub name: &'static str,
    /// Field index in the class net cache, if known for this build.
    pub index: Option<u16>,
    /// Who calls it.
    pub direction: Dir,
    /// Where it runs, if known.
    pub kind: Option<RpcKind>,
    /// Whether it is sent reliably, if known.
    pub reliable: Option<bool>,
    /// Whether a parameter codec was generated; `false` while a parameter type is unresolved.
    pub has_codec: bool,
}

/// Who sends a control channel message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NmtDirection {
    /// The server.
    S2C,
    /// The client.
    C2S,
    /// Either side.
    Both,
}

/// A control channel message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NmtInfo {
    /// The index byte.
    pub index: u8,
    /// Name without the `NMT_` prefix.
    pub name: &'static str,
    /// Who sends it, if known.
    pub direction: Option<NmtDirection>,
    /// Whether a codec was generated; `false` while a parameter type is unresolved.
    pub has_codec: bool,
}
