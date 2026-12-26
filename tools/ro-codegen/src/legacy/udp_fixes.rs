//! The committed decision table of the UDP converters, `legacy/udp-fixes.toml`.
//!
//! Rows that stop matching after a client patch (K36) are reported: [`UdpFixes::unused`] lists the
//! rename, RPC rename, parameter type and secret rows no lookup used.

use std::cell::RefCell;
use std::collections::BTreeSet;

use serde::Deserialize;

use super::LegacyError;

/// File name of the table, for messages.
pub(crate) const UDP_FIXES_NAME: &str = "udp-fixes.toml";

const UDP_FIXES: &str = include_str!("../../legacy/udp-fixes.toml");

/// The whole table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UdpFixes {
    pub phase1: Phase1,
    #[serde(default)]
    pub alias: Vec<Alias>,
    #[serde(default)]
    pub rename: Vec<Rename>,
    #[serde(default)]
    pub rpc_rename: Vec<RpcRename>,
    #[serde(default)]
    pub nmt_type: Vec<NmtType>,
    #[serde(default)]
    pub nmt_param: Vec<NmtParamFix>,
    #[serde(default)]
    pub nmt_meaning: Vec<NmtMeaning>,
    #[serde(default)]
    pub param_type: Vec<ParamType>,
    #[serde(default)]
    pub secret: Vec<SecretRow>,
    #[serde(default)]
    pub sensitive: Vec<SecretRow>,
    /// Which rows were used, as `(table, index)`.
    #[serde(skip)]
    used: RefCell<BTreeSet<(&'static str, usize)>>,
}

/// The type of RPC byte parameters whose enum the dump leaves out, from the engine source.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ParamType {
    /// `<declaring class>.<function>`, or `<declaring class>.*` for every function of the class.
    pub owner: String,
    /// The parameter; absent means every byte parameter without enum of the owner.
    #[serde(default)]
    pub name: Option<String>,
    /// The enum of a `TEnumAsByte` parameter; absent means a plain `uint8`.
    #[serde(rename = "enum", default)]
    pub enum_name: Option<String>,
    pub basis: String,
}

/// A parameter, member, field or NMT parameter that carries a credential (`[[secret]]`) or personal
/// data (`[[sensitive]]`): the converters mark it `secret` or `sensitive` (G-Q-30, R-SEC-1).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SecretRow {
    /// As in [`Rename`]: `<declaring class>.<function>` for an RPC parameter, the struct or the
    /// declaring class for a member or field, [`NMT_OWNER_PREFIX`] and the message for an NMT
    /// parameter.
    pub owner: String,
    /// The client's name of the parameter.
    pub name: String,
    /// Why the value is a credential or personal data; documents the row, it is not written to the
    /// catalog.
    #[expect(dead_code, reason = "read by people, not by the converter")]
    pub basis: String,
}

/// Owner prefix of the secret and sensitive rows of NMT parameters, for example `NMT_Hello`.
pub(crate) const NMT_OWNER_PREFIX: &str = "NMT_";

/// Which records Phase 1 needs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Phase1 {
    /// Capture name prefix of the Dorion login.
    pub capture: String,
    /// Last frame of the set.
    pub boundary_frame: u64,
    /// Where the boundary comes from.
    pub boundary_basis: String,
    pub required_classes: Vec<String>,
    pub required_nmt: Vec<String>,
}

/// A class replicated with the tables of another class.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Alias {
    pub class: String,
    pub table: String,
    pub basis: String,
}

/// A new name for a parameter, member or field.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rename {
    pub owner: String,
    pub name: String,
    pub new: String,
    pub basis: String,
    /// Whether the new name rests on an inference, so that the meaning stays open (gap list).
    #[serde(default)]
    pub guessed: bool,
}

/// A new name for an RPC of a class.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RpcRename {
    pub class: String,
    pub name: String,
    pub new: String,
    pub basis: String,
}

/// The NMT type of a type name of the document.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NmtType {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub basis: String,
}

/// A parameter the document gives by type only, or not at all.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NmtParamFix {
    pub message: String,
    pub name: String,
    /// The document's name this row replaces; absent for a parameter the document does not name.
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(rename = "type", default)]
    pub ty: Option<String>,
    pub meaning: String,
    pub basis: String,
}

/// The meaning of an NMT parameter.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NmtMeaning {
    pub message: String,
    pub param: String,
    pub meaning: String,
}

/// The committed table.
pub(crate) fn load() -> Result<UdpFixes, LegacyError> {
    parse(UDP_FIXES)
}

/// A table from its text.
pub(crate) fn parse(text: &str) -> Result<UdpFixes, LegacyError> {
    toml::from_str(text).map_err(|e| LegacyError::Fixes {
        table: UDP_FIXES_NAME,
        message: e.to_string(),
    })
}

impl UdpFixes {
    fn mark(&self, table: &'static str, index: usize) {
        self.used.borrow_mut().insert((table, index));
    }

    /// The new name of `name` in `owner`, if the table renames it.
    pub(crate) fn renamed(&self, owner: &str, name: &str) -> Option<&Rename> {
        let (i, row) = self
            .rename
            .iter()
            .enumerate()
            .find(|(_, r)| r.owner == owner && r.name == name)?;
        self.mark("rename", i);
        Some(row)
    }

    /// The new name of the RPC `name` of `class`, if the table renames it.
    pub(crate) fn rpc_renamed(&self, class: &str, name: &str) -> Option<&RpcRename> {
        let (i, row) = self
            .rpc_rename
            .iter()
            .enumerate()
            .find(|(_, r)| r.class == class && r.name == name)?;
        self.mark("rpc_rename", i);
        Some(row)
    }

    /// The engine type of the byte parameter `name` of `owner` (`<class>.<function>`).
    pub(crate) fn param_type(&self, owner: &str, name: &str) -> Option<&ParamType> {
        let (i, row) = self.param_type.iter().enumerate().find(|(_, r)| {
            let owner_matches = match r.owner.strip_suffix(".*") {
                Some(class) => owner.split_once('.').is_some_and(|(c, _)| c == class),
                None => r.owner == owner,
            };
            owner_matches && r.name.as_deref().is_none_or(|n| n == name)
        })?;
        self.mark("param_type", i);
        Some(row)
    }

    /// Whether the table marks `name` of `owner` as a secret.
    pub(crate) fn is_secret(&self, owner: &str, name: &str) -> bool {
        self.is_marked("secret", &self.secret, owner, name)
    }

    /// Whether the table marks `name` of `owner` as personal data.
    pub(crate) fn is_sensitive(&self, owner: &str, name: &str) -> bool {
        self.is_marked("sensitive", &self.sensitive, owner, name)
    }

    fn is_marked(&self, table: &'static str, rows: &[SecretRow], owner: &str, name: &str) -> bool {
        let found = rows.iter().position(|r| r.owner == owner && r.name == name);
        if let Some(i) = found {
            self.mark(table, i);
        }
        found.is_some()
    }

    /// The `[[secret]]` and `[[sensitive]]` tables with their names.
    fn marks(&self) -> [(&'static str, &[SecretRow]); 2] {
        [("secret", &self.secret), ("sensitive", &self.sensitive)]
    }

    /// Warnings for the secret and sensitive rows of NMT parameters that no lookup used.
    pub(crate) fn unused_nmt_secrets(&self) -> Vec<String> {
        let used = self.used.borrow();
        let mut out = Vec::new();
        for (table, rows) in self.marks() {
            for (i, r) in rows.iter().enumerate() {
                if r.owner.starts_with(NMT_OWNER_PREFIX) && !used.contains(&(table, i)) {
                    out.push(format!(
                        "{UDP_FIXES_NAME}: [[{table}]] {}.{} matched nothing",
                        r.owner, r.name
                    ));
                }
            }
        }
        out
    }

    /// Warnings for the rows of `tables` that no lookup used. `in_scope` says whether a rename row
    /// belongs to the calling converter: RPC parameter owners have a `.`, struct and class owners
    /// have none.
    pub(crate) fn unused(&self, tables: &[&str], rpc_scope: bool) -> Vec<String> {
        let used = self.used.borrow();
        let mut out = Vec::new();
        let mut check = |table: &'static str, index: usize, what: String| {
            if tables.contains(&table) && !used.contains(&(table, index)) {
                out.push(format!(
                    "{UDP_FIXES_NAME}: [[{table}]] {what} matched nothing"
                ));
            }
        };
        for (i, r) in self.rename.iter().enumerate() {
            if r.owner.contains('.') == rpc_scope {
                check("rename", i, format!("{}.{}", r.owner, r.name));
            }
        }
        for (table, rows) in self.marks() {
            for (i, r) in rows.iter().enumerate() {
                if !r.owner.starts_with(NMT_OWNER_PREFIX) && r.owner.contains('.') == rpc_scope {
                    check(table, i, format!("{}.{}", r.owner, r.name));
                }
            }
        }
        for (i, r) in self.rpc_rename.iter().enumerate() {
            check("rpc_rename", i, format!("{}.{}", r.class, r.name));
        }
        for (i, r) in self.param_type.iter().enumerate() {
            check(
                "param_type",
                i,
                format!("{} {}", r.owner, r.name.as_deref().unwrap_or("*")),
            );
        }
        out
    }
}
