//! Replicated classes: the RepLayout tables, the handle meanings and the class plans (aliases).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::checksum::checksum;
use super::{CMD, ClassLayer, HANDLE_VALUES, StaticClasses, convert, guarded};
use crate::legacy::LegacyError;
use crate::legacy::channels::ChannelMap;
use crate::legacy::sources::{CLASS_NET, ClassNet, DUMP, Dump, NetClass};
use crate::legacy::text::{scrub_observations, scrub_value_source};
use crate::legacy::udp_fixes::{UDP_FIXES_NAME, UdpFixes};
use crate::legacy::ue::{EnumIndex, Prop, name_for, object_path, type_of};
use crate::model::{IntTy, Meta, RepField, RepTy, Status, UdpClass};

#[derive(Deserialize)]
pub(super) struct CmdTables {
    pub(super) classes: BTreeMap<String, CmdClass>,
}

#[derive(Deserialize)]
pub(super) struct CmdClass {
    pub(super) parents: Vec<CmdParent>,
    pub(super) cmds: Vec<Cmd>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CmdParent {
    pub(super) rep_index: u32,
    pub(super) declaring_class: String,
    pub(super) blueprint: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Cmd {
    pub(super) handle: u16,
    pub(super) path: String,
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) kind: String,
    #[serde(default)]
    pub(super) net_serialize_bits: Option<u32>,
    #[serde(rename = "enum", default)]
    pub(super) enum_name: Option<String>,
    pub(super) parent_rep_index: u32,
}

#[derive(Deserialize)]
pub(super) struct HandleValues {
    pub(super) classes: BTreeMap<String, Vec<HandleValue>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HandleValue {
    pub(super) handle: u16,
    #[serde(default)]
    pub(super) semantic: Option<String>,
    #[serde(default)]
    pub(super) value_source: Option<ValueSource>,
}

/// A value source, either one for every actor or one per role of the actor (`local-pawn`, …).
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ValueSource {
    One(String),
    ByRole(BTreeMap<String, String>),
}

impl ValueSource {
    fn text(&self) -> String {
        match self {
            Self::One(s) => s.clone(),
            Self::ByRole(map) => map
                .iter()
                .map(|(role, s)| format!("{role}: {s}"))
                .collect::<Vec<_>>()
                .join("; "),
        }
    }
}

/// `cmd type` → property: `ArrayProperty<StructProperty<PazarPreview>>`, `ObjectProperty<Actor>`.
pub(super) fn cmd_prop(ty: &str) -> Prop {
    let (outer, arg) = match ty.split_once('<') {
        Some((outer, rest)) => (outer, rest.strip_suffix('>')),
        None => (ty, None),
    };
    let mut prop = Prop {
        ty: outer.to_owned(),
        byte_enum_known: true,
        ..Prop::default()
    };
    match outer {
        "StructProperty" => prop.struct_type = arg.map(str::to_owned),
        "ArrayProperty" => prop.inner = arg.map(|a| Box::new(cmd_prop(a))),
        _ => {}
    }
    prop
}

/// What the converter knows about the classes it writes.
pub(super) struct ClassPlan<'a> {
    pub(super) name: String,
    /// The class whose tables it uses (itself, or the parent of an alias).
    pub(super) table: &'a str,
    pub(super) alias_basis: Option<&'a str>,
    pub(super) net: &'a NetClass,
}

pub(super) fn plans<'a>(
    net: &'a ClassNet,
    fixes: &'a UdpFixes,
    dump: &Dump,
    warnings: &mut Vec<String>,
) -> Result<Vec<ClassPlan<'a>>, LegacyError> {
    let mut out: Vec<ClassPlan<'a>> = net
        .classes
        .iter()
        .map(|(name, class)| ClassPlan {
            name: name.clone(),
            table: name,
            alias_basis: None,
            net: class,
        })
        .collect();
    for alias in &fixes.alias {
        let Some(table) = net.classes.get(&alias.table) else {
            warnings.push(format!(
                "{UDP_FIXES_NAME}: alias {} not imported, {} is not in {CLASS_NET}",
                alias.class, alias.table
            ));
            continue;
        };
        let replicated = |class: &str| -> Result<BTreeSet<String>, LegacyError> {
            let record = dump.classes.get(class).ok_or_else(|| {
                convert(
                    &format!("alias {}", alias.class),
                    &format!("{class} is not in {DUMP}"),
                )
            })?;
            Ok(record
                .props
                .iter()
                .filter(|p| p.is_replicated())
                .map(|p| p.name.clone())
                .collect())
        };
        if replicated(&alias.class)? != replicated(&alias.table)? {
            return Err(convert(
                &format!("alias {}", alias.class),
                &format!(
                    "its replicated properties differ from those of {} in {DUMP}",
                    alias.table
                ),
            ));
        }
        let own_net = dump
            .classes
            .get(&alias.class)
            .is_some_and(|r| r.funcs.iter().any(crate::legacy::sources::DumpFunc::is_net));
        if own_net {
            return Err(convert(
                &format!("alias {}", alias.class),
                &format!("it declares a net function of its own in {DUMP}"),
            ));
        }
        out.push(ClassPlan {
            name: alias.class.clone(),
            table: &alias.table,
            alias_basis: Some(&alias.basis),
            net: table,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[expect(
    clippy::too_many_arguments,
    reason = "one conversion step with all its inputs"
)]
pub(super) fn class(
    plan: &ClassPlan<'_>,
    cmd: &CmdTables,
    values: Option<&HandleValues>,
    statics: &StaticClasses,
    map: Option<&ChannelMap>,
    dump: &Dump,
    enums: &EnumIndex<'_>,
    fixes: &UdpFixes,
    phase1: &Option<BTreeSet<String>>,
) -> Result<(UdpClass, ClassLayer), LegacyError> {
    let name = &plan.name;
    let record = dump
        .classes
        .get(name)
        .ok_or_else(|| convert(name, &format!("not in {DUMP}")))?;
    let path = object_path(&record.path).ok_or_else(|| {
        convert(
            name,
            &format!("path {} of {DUMP} has no package", record.path),
        )
    })?;
    if plan
        .net
        .fields
        .iter()
        .any(|f| f.index >= plan.net.max_index)
    {
        return Err(convert(
            name,
            &format!("{CLASS_NET}: a field index is not below maxIndex"),
        ));
    }
    let mut fields = Vec::new();
    let mut handles = Vec::new();
    let table = cmd.classes.get(plan.table);
    let semantics: BTreeMap<u16, &HandleValue> = values
        .and_then(|v| v.classes.get(plan.table))
        .map(|list| list.iter().map(|h| (h.handle, h)).collect())
        .unwrap_or_default();
    if let Some(table) = table {
        for c in &table.cmds {
            let parent = table
                .parents
                .iter()
                .find(|p| p.rep_index == c.parent_rep_index)
                .ok_or_else(|| {
                    convert(name, &format!("{CMD}: handle {} has no parent", c.handle))
                })?;
            let mut prop = cmd_prop(&c.ty);
            prop.enum_name.clone_from(&c.enum_name);
            let mut typed = type_of(&prop, enums, !parent.blueprint);
            if c.kind == "bits" {
                let source_bits = c.net_serialize_bits.and_then(|b| u8::try_from(b).ok());
                match (&typed.ty, source_bits) {
                    (RepTy::Enum(_), Some(b)) if typed.bits != Some(b) => {
                        typed.guessed = Some(format!(
                            "{CMD} gives {b} bits, the catalog enum needs {:?}",
                            typed.bits
                        ));
                        typed.bits = Some(b);
                    }
                    (RepTy::Int(IntTy::U8), Some(8)) | (RepTy::Enum(_), _) => {}
                    _ => {
                        typed.ty = RepTy::Unresolved(c.ty.clone());
                        typed.bits = None;
                        typed.guessed = Some(format!(
                            "{CMD}: {} bits without an enum",
                            c.net_serialize_bits.unwrap_or(0)
                        ));
                    }
                }
            }
            let named = name_for(&c.path, &parent.declaring_class, &typed.ty, fixes);
            let semantic = semantics.get(&c.handle);
            let meaning = semantic
                .and_then(|h| h.semantic.as_deref())
                .map(scrub_observations)
                .map(|t| guarded(t, &format!("{name} {}", c.path)))
                .transpose()?
                .unwrap_or_default();
            let value_source = semantic
                .and_then(|h| h.value_source.as_ref())
                .map(|v| scrub_value_source(&v.text()))
                .filter(|t| !t.is_empty())
                .map(|t| guarded(t, &format!("{name} {}", c.path)))
                .transpose()?;
            handles.push((named.name.clone(), c.handle));
            fields.push(RepField {
                absent: false,
                name: named.name,
                client_name: named.client_name,
                handle: None,
                ty: typed.ty,
                bits: typed.bits,
                cond: None,
                quantization: None,
                meaning,
                secret: fixes.is_secret(&parent.declaring_class, &c.path),
                sensitive: fixes.is_sensitive(&parent.declaring_class, &c.path),
                unit: None,
                range: None,
                value_source,
                status: (typed.guessed.is_some() || named.guessed).then_some(Status::Guessed),
                note: crate::legacy::ue::join_notes(typed.guessed, named.basis),
            });
        }
    } else {
        // A component class: the class net cache lists the properties, no source has handles.
        for f in plan.net.fields.iter().filter(|f| f.kind == "property") {
            let prop = Prop {
                ty: f.ty.clone().unwrap_or_default(),
                byte_enum_known: false,
                ..Prop::default()
            };
            let typed = type_of(&prop, enums, !f.class.ends_with("_C"));
            let named = name_for(&f.name, &f.class, &typed.ty, fixes);
            fields.push(RepField {
                absent: false,
                name: named.name,
                client_name: named.client_name,
                handle: None,
                ty: typed.ty,
                bits: typed.bits,
                cond: None,
                quantization: None,
                meaning: String::new(),
                secret: fixes.is_secret(&f.class, &f.name),
                sensitive: fixes.is_sensitive(&f.class, &f.name),
                unit: None,
                range: None,
                value_source: None,
                status: (typed.guessed.is_some() || named.guessed).then_some(Status::Guessed),
                note: crate::legacy::ue::join_notes(typed.guessed, named.basis),
            });
        }
    }

    let mut source = format!(
        "{CLASS_NET}: class net cache of the dump ({} entries); {DUMP}: path",
        plan.net.fields.len()
    );
    match table {
        Some(_) => source.push_str(&format!(
            "; {CMD}: the RepLayout of {} (handles verified on the capture walks); meanings from {HANDLE_VALUES}",
            plan.table
        )),
        None => source.push_str(&format!(
            "; fields from {CLASS_NET}, no source has their RepLayout handles (gap list)"
        )),
    }
    if let Some(basis) = plan.alias_basis {
        source.push_str(&format!(
            "; tables of {} ({UDP_FIXES_NAME}: {basis})",
            plan.table
        ));
    }
    source.push_str("; replication conditions are not in the sources (gap list)");
    let source = guarded(source, name)?;

    let checksum = checksum(name, statics, map)?;
    let mut layer_source = format!("{CLASS_NET}: maxIndex");
    if table.is_some() {
        layer_source.push_str(&format!("; {CMD}: handles"));
    }
    if let Some((_, from)) = &checksum {
        layer_source.push_str(&format!("; checksum: {from}"));
    }
    let class = UdpClass {
        name: name.clone(),
        path,
        checksum: None,
        net_field_count: None,
        phase: phase1.as_ref().filter(|set| set.contains(name)).map(|_| 1),
        meta: Meta {
            source,
            status: Status::Verified,
            decision: None,
            decision_reason: None,
            merged: None,
        },
        fields,
    };
    let layer = ClassLayer {
        name: name.clone(),
        checksum: checksum.map(|(c, _)| c),
        net_field_count: plan.net.max_index,
        meta: Meta {
            source: layer_source,
            status: Status::Verified,
            decision: None,
            decision_reason: None,
            merged: None,
        },
        handles,
    };
    Ok((class, layer))
}
