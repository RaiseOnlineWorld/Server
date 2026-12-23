//! The structs of the UDP protocol: every struct a field, an RPC parameter or another struct uses,
//! member by member from the dump, with array elements and byte enums from the SDK header.

use std::collections::{BTreeMap, BTreeSet};

use super::classes::{CmdTables, cmd_prop};
use super::convert;
use crate::legacy::LegacyError;
use crate::legacy::sources::{ClassNet, DUMP, Dump, DumpProp, SDK, Sdk, member_prop};
use crate::legacy::udp_fixes::UdpFixes;
use crate::legacy::ue::{EnumIndex, is_member_struct, name_for, type_of};
use crate::model::{Meta, RepTy, RpcParam, Status, StructDef};

/// The structs that RPC parameters and the given classes' fields use directly.
pub(super) fn direct_structs(net: &ClassNet, cmd: &CmdTables) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for class in net.classes.values() {
        for f in class.fields.iter().filter(|f| f.kind == "rpc") {
            for p in &f.params {
                out.extend(p.structs().map(str::to_owned));
            }
        }
    }
    for class in cmd.classes.values() {
        for c in &class.cmds {
            let mut prop = Some(cmd_prop(&c.ty));
            while let Some(p) = prop {
                out.extend(p.struct_type.clone());
                prop = p.inner.map(|b| *b);
            }
        }
    }
    out.retain(|s| is_member_struct(s));
    out
}

/// The members of a dump struct, those of its super struct first.
pub(super) fn members<'d>(
    dump: &'d Dump,
    name: &str,
) -> Result<Vec<(&'d str, &'d DumpProp)>, LegacyError> {
    let mut chain = Vec::new();
    let mut current = name;
    while !current.is_empty() {
        let record = dump.structs.get(current).ok_or_else(|| {
            convert(
                &format!("struct {name}"),
                &format!("{current} is not in {DUMP}"),
            )
        })?;
        chain.push(record);
        if chain.len() > 32 {
            return Err(convert(&format!("struct {name}"), "super chain too deep"));
        }
        current = &record.super_name;
    }
    Ok(chain
        .into_iter()
        .rev()
        .flat_map(|r| r.props.iter().map(move |p| (r.name.as_str(), p)))
        .collect())
}

pub(super) fn structs(
    roots: BTreeSet<String>,
    dump: &Dump,
    sdk: &Sdk,
    enums: &EnumIndex<'_>,
    fixes: &UdpFixes,
) -> Result<Vec<StructDef>, LegacyError> {
    let mut done: BTreeMap<String, StructDef> = BTreeMap::new();
    let mut open: Vec<String> = roots.into_iter().collect();
    while let Some(name) = open.pop() {
        if done.contains_key(&name) {
            continue;
        }
        let record = dump
            .structs
            .get(&name)
            .ok_or_else(|| convert(&format!("struct {name}"), &format!("not in {DUMP}")))?;
        let native = record.path.starts_with("//Script/");
        let mut fields = Vec::new();
        for (owner, p) in members(dump, &name)? {
            let prop = member_prop(p, owner, sdk);
            let typed = type_of(&prop, enums, native);
            let mut element = Some(&typed.ty);
            while let Some(ty) = element {
                match ty {
                    RepTy::Struct(s) if !done.contains_key(s) => open.push(s.clone()),
                    RepTy::Array(inner) => {
                        element = Some(inner);
                        continue;
                    }
                    _ => {}
                }
                element = None;
            }
            let named = name_for(&p.name, &name, &typed.ty, fixes);
            fields.push(RpcParam {
                name: named.name,
                client_name: named.client_name,
                ty: typed.ty,
                bits: typed.bits,
                meaning: String::new(),
                secret: fixes.is_secret(&name, &p.name),
                sensitive: fixes.is_sensitive(&name, &p.name),
                unit: None,
                range: None,
                value_source: None,
                status: (typed.guessed.is_some() || named.guessed).then_some(Status::Guessed),
                note: crate::legacy::ue::join_notes(typed.guessed, named.basis),
            });
        }
        let source = format!(
            "{DUMP}: struct {} ({} members); array elements and byte enums from {SDK}",
            record.path,
            fields.len()
        );
        done.insert(
            name.clone(),
            StructDef {
                name,
                meta: Meta {
                    source,
                    status: Status::Verified,
                    decision: None,
                    decision_reason: None,
                    merged: None,
                },
                fields,
            },
        );
    }
    Ok(done.into_values().collect())
}
