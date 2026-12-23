//! Checks of structs, replicated classes and RPCs.

use std::collections::BTreeSet;

use super::{Checker, FieldView, PHASE_1, Quantity, TyState, ValidationError, duplicates};
use crate::kind::rpc_key;
use crate::model::{Catalog, IntTy, RepField, RepTy, RpcParam};

impl Checker<'_> {
    pub(super) fn udp(&mut self) {
        let catalog = self.catalog;
        for s in &catalog.structs {
            let phase_1 = self.phase_1_uses.structs.contains(&*s.name);
            let fields: Vec<_> = s.fields.iter().map(|f| param_view(f, "fields")).collect();
            self.record("struct", &s.name, &s.meta, phase_1, &fields);
            if is_recursive(catalog, &s.name) {
                self.invalid("struct", &s.name, "", "the struct contains itself");
            }
            for f in &s.fields {
                self.rep_type("struct", &s.name, &f.name, &f.ty, f.bits);
            }
        }
        for class in &catalog.udp_classes {
            // A field the build does not have is no open point of the build.
            let present = class.fields.iter().filter(|f| !f.absent);
            let fields: Vec<_> = present.map(field_view).collect();
            let phase_1 = class.phase == PHASE_1;
            self.record("udp_class", &class.name, &class.meta, phase_1, &fields);
            for f in &class.fields {
                self.rep_type("udp_class", &class.name, &f.name, &f.ty, f.bits);
                match (f.ty == RepTy::RepMovement, f.quantization.is_some()) {
                    (true, false) => self.findings.push(ValidationError::MissingQuantization {
                        class: class.name.clone(),
                        field: f.name.clone(),
                    }),
                    (false, true) => self.invalid(
                        "udp_class",
                        &class.name,
                        &f.name,
                        "`quantization` belongs only to a `rep_movement` field",
                    ),
                    _ => {}
                }
            }
            self.handles(&class.name, &class.fields);
        }
        let indices = catalog.rpcs.iter().filter_map(|r| {
            let places = self.places("rpc", &rpc_key(&r.class, &r.name));
            r.index.map(|i| (format!("{} {i}", r.class), places))
        });
        let found = duplicates("rpc_index", indices);
        self.findings.extend(found);
        for rpc in &catalog.rpcs {
            let key = rpc_key(&rpc.class, &rpc.name);
            let params: Vec<_> = rpc.params.iter().map(|p| param_view(p, "params")).collect();
            self.record("rpc", &key, &rpc.meta, rpc.phase == PHASE_1, &params);
            for p in &rpc.params {
                self.rep_type("rpc", &key, &p.name, &p.ty, p.bits);
            }
            if rpc.kind.is_some_and(|k| k.direction() != rpc.direction) {
                self.invalid("rpc", &key, "", "`kind` does not agree with `direction`");
            }
            let class = catalog.udp_classes.iter().find(|c| c.name == rpc.class);
            let count = class.and_then(|c| c.net_field_count);
            match (rpc.index, count) {
                (None, _) => self.findings.push(ValidationError::MissingIndex { key }),
                (Some(index), Some(count)) if index >= count => {
                    let reason = format!("index {index} is not below net_field_count {count}");
                    self.invalid("rpc", &key, "", reason);
                }
                _ => {}
            }
        }
    }

    fn handles(&mut self, class: &str, fields: &[RepField]) {
        let places = self.places("udp_class", class);
        let handles = fields
            .iter()
            .filter_map(|f| f.handle)
            .map(|h| (format!("{class} {h}"), places.clone()));
        self.findings.extend(duplicates("rep_handle", handles));
        let missing: Vec<_> = fields
            .iter()
            .filter(|f| f.handle.is_none() && !f.absent)
            .map(|f| f.name.clone())
            .collect();
        if !missing.is_empty() {
            self.findings.push(ValidationError::MissingHandle {
                class: class.to_owned(),
                fields: missing,
            });
        }
    }

    /// Enum and struct references, the bit width, and array elements that take no bits.
    fn rep_type(
        &mut self,
        kind: &'static str,
        key: &str,
        field: &str,
        ty: &RepTy,
        bits: Option<u8>,
    ) {
        if let RepTy::Array(element) = ty
            && min_bits(self.catalog, element, 0) == 0
        {
            let reason = "an element of the array can be zero bits long; a struct without members \
                          describes nothing (use `unresolved:` while they are not known)";
            self.invalid(kind, key, field, reason);
        }
        let width = match ty.element() {
            RepTy::Int(int) => int.bits(),
            RepTy::Enum(name) => {
                let Some(e) = self.enums.get(&**name).copied() else {
                    return self.unknown_reference(kind, key, field, format!("enum {name}"));
                };
                let width = e.underlying.map_or(64, IntTy::bits);
                match bits {
                    None => self.invalid(kind, key, field, "an enum needs `bits`"),
                    Some(bits) if (1..=width).contains(&bits) => {
                        // Enums are sent as unsigned numbers.
                        let fits =
                            |v: i64| u64::try_from(v).is_ok_and(|v| bits > 63 || v >> bits == 0);
                        self.enum_values_fit(kind, key, field, e, fits);
                    }
                    Some(_) => {}
                }
                width
            }
            RepTy::Unresolved(_) | RepTy::Unknown(_) => return,
            other => {
                if let RepTy::Struct(name) = other
                    && !self.structs.contains(&**name)
                {
                    self.unknown_reference(kind, key, field, format!("struct {name}"));
                }
                if bits.is_some() {
                    self.invalid(kind, key, field, format!("`{other}` takes no `bits`"));
                }
                return;
            }
        };
        if bits.is_some_and(|bits| bits == 0 || bits > width) {
            self.invalid(kind, key, field, format!("`bits` must be 1 to {width}"));
        }
    }
}

/// Structs nest at most this deep; deeper means recursion, which is reported on its own.
const MAX_STRUCT_DEPTH: usize = 32;

/// The fewest bits a value of the type takes on the wire. Types without a codec count as one bit,
/// so that only empty structs give zero.
pub(crate) fn min_bits(c: &Catalog, ty: &RepTy, depth: usize) -> u64 {
    match ty {
        RepTy::Struct(name) if depth < MAX_STRUCT_DEPTH => {
            let Some(s) = c.structs.iter().find(|s| s.name == *name) else {
                // Reported as an unknown reference.
                return 1;
            };
            s.fields
                .iter()
                .map(|f| {
                    let natural = min_bits(c, &f.ty, depth + 1);
                    f.bits.map_or(natural, u64::from)
                })
                .sum()
        }
        RepTy::Struct(_) => 1,
        RepTy::Array(_) => 16,
        RepTy::Int(int) => u64::from(int.bits()),
        _ => 1,
    }
}

/// The structs that a struct contains directly.
fn members<'c>(c: &'c Catalog, name: &str) -> Vec<&'c str> {
    let definitions = c.structs.iter().filter(|s| s.name == name);
    let types = definitions.flat_map(|s| s.fields.iter().map(|f| f.ty.element()));
    types
        .filter_map(|ty| match ty {
            RepTy::Struct(name) => Some(&**name),
            _ => None,
        })
        .collect()
}

/// Whether a struct contains itself, directly, in an array or through other structs.
fn is_recursive(c: &Catalog, name: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut open = members(c, name);
    while let Some(member) = open.pop() {
        if member == name {
            return true;
        }
        if seen.insert(member) {
            open.extend(members(c, member));
        }
    }
    false
}

fn ty_state(ty: &RepTy) -> TyState {
    match ty.element() {
        RepTy::Unresolved(_) => TyState::Unresolved(ty.to_string()),
        RepTy::Unknown(_) => TyState::Unknown(ty.to_string()),
        _ => TyState::Known,
    }
}

/// Whether a value of this type is a quantity (R-PROTO-1): numbers, vectors, rotators and times,
/// also as array elements; not enums, booleans, strings, objects or structs.
fn is_quantity(ty: &RepTy) -> bool {
    matches!(
        ty.element(),
        RepTy::Int(_)
            | RepTy::F32
            | RepTy::F64
            | RepTy::Vector
            | RepTy::Vector2d
            | RepTy::VectorQ
            | RepTy::VectorQ10
            | RepTy::VectorQ100
            | RepTy::VectorQNormal
            | RepTy::Rotator
            | RepTy::Quat
            | RepTy::DateTime
    )
}

fn field_view(f: &RepField) -> FieldView<'_> {
    FieldView {
        path: f.name.clone(),
        place: format!("fields/{}", f.name),
        name: &f.name,
        meaning: &f.meaning,
        status: f.status,
        ty: ty_state(&f.ty),
        quantity: is_quantity(&f.ty).then(|| Quantity::of(f.unit.as_deref(), f.range.as_deref())),
    }
}

fn param_view<'p>(p: &'p RpcParam, list: &str) -> FieldView<'p> {
    FieldView {
        path: p.name.clone(),
        place: format!("{list}/{}", p.name),
        name: &p.name,
        meaning: &p.meaning,
        status: p.status,
        ty: ty_state(&p.ty),
        quantity: is_quantity(&p.ty).then(|| Quantity::of(p.unit.as_deref(), p.range.as_deref())),
    }
}
