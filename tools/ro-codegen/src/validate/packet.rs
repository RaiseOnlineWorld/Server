//! Checks of the packet-layer records (`[[packet]]`) and of constants.

use super::{Checker, FieldView, PHASE_1, Quantity, TyState};
use crate::model::{ConstModule, ConstValue, IntTy, PacketField, PacketRecord, PacketTy};

/// Whether a field of this type has an integer value that conditions and enums can use.
pub(crate) fn is_integer(ty: &PacketTy) -> bool {
    matches!(
        ty,
        PacketTy::Bool
            | PacketTy::Uint
            | PacketTy::U8
            | PacketTy::U16
            | PacketTy::U32
            | PacketTy::IntPacked
            | PacketTy::SerializeInt
    )
}

/// Largest value a field of an integer type can carry, if it has a bound.
pub(crate) fn max_value(f: &PacketField) -> Option<i64> {
    match f.ty {
        PacketTy::Bool => Some(1),
        PacketTy::Uint => f.bits.map(|b| (1i64 << b.min(32)) - 1),
        PacketTy::U8 => Some(i64::from(u8::MAX)),
        PacketTy::U16 => Some(i64::from(u16::MAX)),
        PacketTy::U32 | PacketTy::IntPacked => Some(i64::from(u32::MAX)),
        PacketTy::SerializeInt => f.max.map(|m| i64::from(m) - 1),
        _ => None,
    }
}

impl Checker<'_> {
    pub(super) fn packets(&mut self) {
        let c = self.catalog;
        for r in &c.packets {
            let views: Vec<_> = r
                .fields
                .iter()
                .map(|f| FieldView {
                    path: f.name.clone(),
                    place: format!("fields/{}", f.name),
                    name: &f.name,
                    meaning: &f.meaning,
                    status: f.status,
                    ty: match &f.ty {
                        PacketTy::Unknown(ty) => TyState::Unknown(ty.clone()),
                        _ => TyState::Known,
                    },
                    // A one-bit flag and an enum need no unit.
                    quantity: ((is_integer(&f.ty)
                        && f.ty != PacketTy::Bool
                        && f.enum_name.is_none())
                        || f.ty == PacketTy::F64)
                        .then(|| Quantity::of(f.unit.as_deref(), f.range.as_deref())),
                })
                .collect();
            self.record("packet", &r.name, &r.meta, r.phase == PHASE_1, &views);
            for (index, f) in r.fields.iter().enumerate() {
                self.packet_field(r, index, f);
            }
        }
    }

    fn packet_field(&mut self, r: &PacketRecord, index: usize, f: &PacketField) {
        let key = &r.name;
        let earlier = r.fields.get(..index).unwrap_or_default();
        let mut wrong = Vec::new();
        let allowed: &[&str] = match f.ty {
            PacketTy::Uint => &["bits"],
            PacketTy::Bytes => &["len"],
            PacketTy::SerializeInt => &["max"],
            PacketTy::NotifyHistory => &["count", "max"],
            PacketTy::RestBytes => &["min", "max"],
            _ => &[],
        };
        if f.reset.is_some() && f.ty != PacketTy::NotifyHistory {
            wrong.push(format!("`reset` not allowed for type `{}`", f.ty));
        }
        let given = [
            ("bits", f.bits.is_some()),
            ("len", f.len.is_some()),
            ("max", f.max.is_some()),
            ("min", f.min.is_some()),
            ("count", f.count.is_some()),
        ];
        for (name, present) in given {
            if present != allowed.contains(&name) {
                let what = if present { "not allowed" } else { "missing" };
                wrong.push(format!("`{name}` {what} for type `{}`", f.ty));
            }
        }
        match f.ty {
            PacketTy::Uint if f.bits.is_some_and(|b| !(1..=32).contains(&b)) => {
                wrong.push("`bits` must be 1 to 32".to_owned());
            }
            PacketTy::Bytes if f.len == Some(0) => wrong.push("`len` must be at least 1".into()),
            PacketTy::SerializeInt if f.max.is_some_and(|m| m < 2) => {
                wrong.push("`max` must be at least 2".to_owned());
            }
            PacketTy::NotifyHistory => {
                let target = f
                    .count
                    .as_deref()
                    .and_then(|name| earlier.iter().find(|e| e.name == name));
                match target {
                    Some(t) if t.ty == PacketTy::Uint && t.when.is_none() => {
                        let reset = max_value(t).unwrap_or(0);
                        if f.max.is_some_and(|m| m == 0 || i64::from(m) > reset) {
                            wrong.push(format!(
                                "`max` must be 1 to {reset}, the reset code of `{}`",
                                t.name
                            ));
                        }
                        if let Some(name) = &f.reset {
                            let constant =
                                self.catalog.constants.iter().find(|k| {
                                    k.name == *name && k.module == Some(ConstModule::Packet)
                                });
                            let value = constant.and_then(|k| match k.value {
                                Some(ConstValue::Int(v)) => Some(v),
                                Some(ConstValue::Hex(v)) => i64::try_from(v).ok(),
                                _ => None,
                            });
                            // The generated code reads it with `u32::from`.
                            let widens = constant.is_some_and(|k| {
                                matches!(k.ty, Some(IntTy::U8 | IntTy::U16 | IntTy::U32))
                            });
                            match value {
                                Some(_) if !widens => wrong.push(format!(
                                    "`reset` constant `{name}` must have type `u8`, `u16` or `u32`"
                                )),
                                Some(v) if v == reset => {}
                                Some(v) => wrong.push(format!(
                                    "`reset` constant `{name}` is {v}, the reset code of `{}` is {reset}",
                                    t.name
                                )),
                                None => wrong.push(format!(
                                    "`reset` must name an integer constant of module `packet`, not `{name}`"
                                )),
                            }
                        }
                    }
                    _ => wrong
                        .push("`count` must name an earlier unconditional `uint` field".to_owned()),
                }
            }
            PacketTy::RestBytes => {
                if index + 1 != r.fields.len() {
                    wrong.push("`rest_bytes` must be the last field".to_owned());
                }
                if f.when.is_some() || f.direction.is_some() {
                    wrong.push("`rest_bytes` cannot be conditional".to_owned());
                }
                if f.min.zip(f.max).is_some_and(|(min, max)| min > max) {
                    wrong.push("`min` is larger than `max`".to_owned());
                }
            }
            _ => {}
        }
        if let Some(name) = &f.enum_name {
            match self.enums.get(name.as_str()).copied() {
                None => self.unknown_reference("packet", key, &f.name, format!("enum `{name}`")),
                Some(_) if f.ty == PacketTy::Bool || !is_integer(&f.ty) => {
                    wrong.push(format!("an enum needs an integer type, not `{}`", f.ty));
                }
                Some(e) => {
                    let bound = max_value(f).unwrap_or(i64::MAX);
                    self.enum_values_fit("packet", key, &f.name, e, |v| (0..=bound).contains(&v));
                }
            }
        }
        for c in f.when.iter().flat_map(|w| w.comparisons()) {
            match earlier.iter().find(|e| e.name == c.field) {
                Some(e) if is_integer(&e.ty) => {}
                Some(e) => wrong.push(format!("`when` tests `{}`, a `{}`", e.name, e.ty)),
                None => self.unknown_reference(
                    "packet",
                    key,
                    &f.name,
                    format!("field `{}` before it", c.field),
                ),
            }
        }
        for reason in wrong {
            self.invalid("packet", key, &f.name, reason);
        }
    }

    pub(super) fn constants(&mut self) {
        let c = self.catalog;
        for k in &c.constants {
            self.record("constant", &k.name, &k.meta, false, &[]);
            let reason = match (&k.value, k.ty) {
                (None, _) if k.per_build => Some(
                    "no value: the build layer must supply the value of a `per_build` constant"
                        .to_owned(),
                ),
                (None, _) => Some("no value".to_owned()),
                (Some(ConstValue::Str(_)), Some(_)) => {
                    Some("`type` is only for integer values".to_owned())
                }
                (Some(ConstValue::Int(v)), Some(ty)) if !ty.contains(*v) => {
                    Some(format!("{v} does not fit into {}", ty.as_str()))
                }
                (Some(ConstValue::Hex(v)), Some(ty)) if !hex_fits(*v, ty) => {
                    Some(format!("{v:#x} does not fit into {}", ty.as_str()))
                }
                _ => None,
            };
            if let Some(reason) = reason {
                self.invalid("constant", &k.name, "value", reason);
            }
        }
    }
}

fn hex_fits(v: u64, ty: IntTy) -> bool {
    match i64::try_from(v) {
        Ok(v) => ty.contains(v),
        Err(_) => ty == IntTy::U64,
    }
}
