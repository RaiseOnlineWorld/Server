//! Checks that the parts of TCP fields fit together, so that a codec can be derived from them.

use std::collections::BTreeSet;

use super::tcp::{MESSAGE, join};
use super::{Checker, ValidationError};
use crate::model::{
    CmpOp, Cond, Encoding, EnumDef, FieldConst, LenSpec, TcpField, TcpTy, is_identifier,
};

/// An enclosing field list, the position in it, and what is known about the struct or array that
/// contains the list.
struct Level<'c> {
    fields: &'c [TcpField],
    /// Index of the field being looked at in `fields`.
    index: usize,
    /// The condition of the containing struct or array.
    cond: Option<&'c Cond>,
    /// Whether the containing field is a struct whose byte length is on the wire.
    sized: bool,
}

impl<'c> Level<'c> {
    fn earlier(&self) -> &'c [TcpField] {
        self.fields.get(..self.index).unwrap_or_default()
    }
}

/// The field being checked.
struct Current<'a, 'c> {
    /// Key of the message.
    key: &'a str,
    /// Path within the message.
    path: &'a str,
    field: &'c TcpField,
    /// The field lists around it, outermost first; the last one is its own.
    scope: &'a [Level<'c>],
}

impl<'c> Current<'_, 'c> {
    /// The earlier fields of its own list.
    fn siblings(&self) -> &'c [TcpField] {
        self.scope.last().map_or(&[], Level::earlier)
    }

    /// Every visible field with that name, innermost first, with the index of its level.
    fn visible_all(&self, name: &str) -> Vec<(usize, &'c TcpField)> {
        visible_in(self.scope, name)
    }

    /// The field a condition refers to: the innermost one with that name.
    fn visible(&self, name: &str) -> Option<&'c TcpField> {
        self.visible_all(name).first().map(|(_, f)| *f)
    }

    /// Whether the field is inside a struct whose byte length is on the wire.
    fn in_sized_struct(&self) -> bool {
        self.scope.iter().any(|level| level.sized)
    }
}

fn visible_in<'c>(scope: &[Level<'c>], name: &str) -> Vec<(usize, &'c TcpField)> {
    let levels = scope.iter().enumerate().rev();
    levels
        .flat_map(|(i, level)| level.earlier().iter().rev().map(move |f| (i, f)))
        .filter(|(_, f)| f.name == name)
        .collect()
}

/// Whether `target` is the byte length of a struct of its list.
fn is_struct_length(list: &[TcpField], target: &TcpField) -> bool {
    list.iter().any(|f| {
        matches!(f.ty, TcpTy::Struct(_)) && f.len == Some(LenSpec::Field(target.name.clone()))
    })
}

/// The fewest bytes a field takes on the wire.
pub(crate) fn min_size(f: &TcpField) -> u64 {
    if f.cond.is_some() || f.absent {
        return 0;
    }
    let len_bytes = |len: &Option<LenSpec>| match len {
        Some(LenSpec::Fixed(n)) => u64::from(*n),
        Some(LenSpec::Prefix(int)) => u64::from(int.bits() / 8),
        _ => 0,
    };
    match &f.ty {
        TcpTy::Int(int) => u64::from(int.bits() / 8),
        TcpTy::Bool8 => 1,
        TcpTy::F32 | TcpTy::FString => 4,
        TcpTy::F64 => 8,
        TcpTy::String | TcpTy::Bytes | TcpTy::ZlibMessage => len_bytes(&f.len),
        TcpTy::Struct(_) => {
            let prefix = match &f.len {
                Some(LenSpec::Prefix(int)) => u64::from(int.bits() / 8),
                _ => 0,
            };
            prefix.saturating_add(f.fields.iter().map(min_size).sum::<u64>())
        }
        TcpTy::Array(_) => match &f.len {
            Some(LenSpec::Fixed(n)) => {
                u64::from(*n).saturating_mul(f.fields.iter().map(min_size).sum::<u64>())
            }
            other => len_bytes(other),
        },
        TcpTy::Unresolved(_) | TcpTy::Unknown(_) => 0,
    }
}

impl<'c> Checker<'c> {
    pub(super) fn tcp_fields(&mut self, key: &str, fields: &'c [TcpField]) {
        self.field_list(key, fields, None, false, &mut Vec::new(), "");
    }

    fn field_list(
        &mut self,
        key: &str,
        fields: &'c [TcpField],
        cond: Option<&'c Cond>,
        sized: bool,
        scope: &mut Vec<Level<'c>>,
        parent: &str,
    ) {
        let top_level = scope.is_empty();
        for (i, field) in fields.iter().enumerate() {
            let path = &join(parent, &field.name);
            scope.push(Level {
                fields,
                index: i,
                cond,
                sized,
            });
            let current = Current {
                key,
                path,
                field,
                scope,
            };
            self.field(&current);
            let is_sized = matches!(field.ty, TcpTy::Struct(_)) && field.len.is_some();
            self.field_list(
                key,
                &field.fields,
                field.cond.as_ref(),
                is_sized,
                scope,
                path,
            );
            scope.pop();
            let is_struct = matches!(field.ty, TcpTy::Struct(_));
            let is_last = top_level && i + 1 == fields.len();
            if field.len == Some(LenSpec::Rest) && !is_last && !is_struct {
                let reason = "`rest` is only possible for the last field of the message";
                self.invalid(MESSAGE, key, path, reason);
            }
        }
    }

    fn field(&mut self, at: &Current<'_, 'c>) {
        if !is_identifier(&at.field.name) {
            self.invalid(MESSAGE, at.key, at.path, "the name is not an identifier");
        }
        self.parts(at);
        self.secret(at);
        self.enum_reference(at);
        self.constant(at);
        let derives: Vec<&str> = at.field.derives().collect();
        if let [len, inflated] = derives[..]
            && len == inflated
        {
            let reason = format!("`{len}` cannot be both the length and the inflated length");
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
        for name in derives {
            self.length_reference(at, name);
        }
        let comparisons = at.field.cond.iter().flat_map(Cond::comparisons);
        let names: BTreeSet<_> = comparisons.map(|c| &*c.field).collect();
        for name in names {
            self.condition_reference(at, name);
        }
        let fields = &at.field.fields;
        if matches!(at.field.ty, TcpTy::Array(_))
            && !fields.is_empty()
            && fields.iter().map(min_size).sum::<u64>() == 0
        {
            let reason = "an element of the array can be zero bytes long";
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
        if at.field.encoding == Some(Encoding::Unresolved) {
            self.findings.push(ValidationError::UnresolvedEncoding {
                kind: MESSAGE,
                key: at.key.to_owned(),
                field: at.path.to_owned(),
            });
        }
    }

    /// Which keys a type needs, allows and excludes.
    fn parts(&mut self, at: &Current<'_, '_>) {
        use Need::{No, Optional, Yes};
        let f = at.field;
        // The needs of: len, fields, inflated_len, encoding, enum, const.
        let needs = match &f.ty {
            TcpTy::Int(_) => [No, No, No, No, Optional, Optional],
            TcpTy::Bool8 => [No, No, No, No, No, Optional],
            TcpTy::F32 | TcpTy::F64 | TcpTy::FString => [No; 6],
            TcpTy::String => [Yes, No, No, Yes, No, Optional],
            TcpTy::Bytes => [Yes, No, No, No, No, Optional],
            TcpTy::Struct(_) => [Optional, Yes, No, No, No, No],
            TcpTy::Array(_) => [Yes, Yes, No, No, No, No],
            TcpTy::ZlibMessage => [Yes, No, Yes, No, No, No],
            TcpTy::Unresolved(_) | TcpTy::Unknown(_) => return,
        };
        let present = [
            ("len", f.len.is_some()),
            ("fields", !f.fields.is_empty()),
            ("inflated_len", f.inflated_len.is_some()),
            ("encoding", f.encoding.is_some()),
            ("enum", f.enum_name.is_some()),
            ("const", f.constant.is_some()),
        ];
        for (need, (part, present)) in needs.into_iter().zip(present) {
            let verb = match (need, present) {
                (Yes, false) => "needs",
                (No, true) => "takes no",
                _ => continue,
            };
            let reason = format!("`{}` {verb} `{part}`", f.ty);
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
        if matches!(f.ty, TcpTy::Struct(_))
            && matches!(f.len, Some(LenSpec::Fixed(_) | LenSpec::Rest))
        {
            let reason = "the `len` of a struct must be `prefix` or `field`";
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
    }

    /// A `secret` or `sensitive` field holds a value of its own: not a constant (it is in the
    /// catalog and the code), not a struct or array (their members are marked one by one).
    fn secret(&mut self, at: &Current<'_, '_>) {
        let f = at.field;
        for (marked, key) in [(f.secret, "secret"), (f.sensitive, "sensitive")] {
            if !marked {
                continue;
            }
            let reason = if f.constant.is_some() {
                format!("a constant is in the catalog and the code: it is not `{key}`")
            } else if matches!(f.ty, TcpTy::Struct(_) | TcpTy::Array(_)) {
                format!("a struct or array is not `{key}`; mark its members")
            } else {
                continue;
            };
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
    }

    fn enum_reference(&mut self, at: &Current<'_, '_>) {
        let Some(name) = at.field.enum_name.as_deref() else {
            return;
        };
        match (self.enums.get(name).copied(), &at.field.ty) {
            (None, _) => {
                self.unknown_reference(MESSAGE, at.key, at.path, format!("enum {name}"));
            }
            (Some(e), TcpTy::Int(int)) => {
                self.enum_values_fit(MESSAGE, at.key, at.path, e, |v| int.contains(v));
            }
            _ => {}
        }
    }

    /// The enum a field names, if it exists.
    fn enum_of(&self, f: &TcpField) -> Option<&'c EnumDef> {
        f.enum_name
            .as_deref()
            .and_then(|n| self.enums.get(n).copied())
    }

    fn constant(&mut self, at: &Current<'_, '_>) {
        let f = at.field;
        let Some(constant) = &f.constant else {
            if f.const_policy.is_some() {
                self.invalid(MESSAGE, at.key, at.path, "`const_policy` needs `const`");
            }
            return;
        };
        let reason = match (&f.ty, constant) {
            (TcpTy::Int(int), FieldConst::Int(v)) if !int.contains(*v) => {
                format!("the constant {v} does not fit into {}", f.ty)
            }
            (TcpTy::Int(_), FieldConst::Int(v))
                if self
                    .enum_of(f)
                    .is_some_and(|e| !e.wire_values().iter().any(|x| x.value == *v)) =>
            {
                let e = f.enum_name.as_deref().unwrap_or_default();
                format!("the constant {v} is not a value of `{e}`")
            }
            (TcpTy::Bool8, FieldConst::Int(v)) if !(0..=1).contains(v) => {
                format!("the constant {v} does not fit into {}", f.ty)
            }
            (TcpTy::Int(_) | TcpTy::Bool8, FieldConst::Hex(_)) => {
                format!("the constant of `{}` must be an `int`", f.ty)
            }
            (TcpTy::Bytes | TcpTy::String, FieldConst::Int(_)) => {
                format!("the constant of `{}` must be `hex`", f.ty)
            }
            (TcpTy::Bytes | TcpTy::String, FieldConst::Hex(bytes)) => {
                let len = bytes.len();
                let fits_int =
                    |int: crate::model::IntTy| i64::try_from(len).is_ok_and(|l| int.contains(l));
                let fits = match &f.len {
                    Some(LenSpec::Fixed(n)) => u32::try_from(len).is_ok_and(|len| len == *n),
                    Some(LenSpec::Prefix(int)) => fits_int(*int),
                    Some(LenSpec::Field(name)) => {
                        let target = at.siblings().iter().find(|s| s.name == *name);
                        match target.map(|t| &t.ty) {
                            Some(TcpTy::Int(int)) => fits_int(*int),
                            _ => true,
                        }
                    }
                    _ => true,
                };
                if fits {
                    return;
                }
                format!("the constant has {len} bytes, which `len` does not allow")
            }
            _ => return,
        };
        self.invalid(MESSAGE, at.key, at.path, reason);
    }

    /// The encoder computes the target from this field, so the two must belong together.
    fn length_reference(&mut self, at: &Current<'_, 'c>, name: &str) {
        let siblings = at.siblings();
        let Some(target) = siblings.iter().find(|f| f.name == name) else {
            if at.visible(name).is_some() {
                let reason = format!("the length field `{name}` must be in the same field list");
                self.invalid(MESSAGE, at.key, at.path, reason);
            } else {
                self.unknown_reference(MESSAGE, at.key, at.path, format!("field {name}"));
            }
            return;
        };
        let user = siblings.iter().find(|f| f.derives().any(|n| n == name));
        let reason = if !matches!(target.ty, TcpTy::Int(_)) {
            format!("`{name}` is not an integer")
        } else if target.enum_name.is_some() {
            format!("the length field `{name}` names an enum; the encoder computes it")
        } else if let Some(user) = user {
            format!("`{name}` is already the length of `{}`", user.name)
        } else if target.constant.is_some() {
            format!("the length field `{name}` has a `const`")
        } else if target.cond != at.field.cond {
            format!("must have the same `cond` as its length field `{name}`")
        } else {
            return;
        };
        self.invalid(MESSAGE, at.key, at.path, reason);
    }

    fn condition_reference(&mut self, at: &Current<'_, 'c>, name: &str) {
        let all = at.visible_all(name);
        let Some(&(level, target)) = all.first() else {
            return self.unknown_reference(MESSAGE, at.key, at.path, format!("field {name}"));
        };
        if all.len() > 1 {
            let reason = format!("`{name}` names more than one field that is visible here");
            return self.invalid(MESSAGE, at.key, at.path, reason);
        }
        if !matches!(target.ty, TcpTy::Int(_) | TcpTy::Bool8) {
            let reason = format!("`{name}` is not an integer");
            return self.invalid(MESSAGE, at.key, at.path, reason);
        }
        let list = at.scope.get(level).map_or(&[][..], |l| l.fields);
        if at.in_sized_struct() && is_struct_length(list, target) {
            let reason = format!(
                "`{name}` is the byte length of a struct, which a member of a struct with a byte \
                 length must not test"
            );
            return self.invalid(MESSAGE, at.key, at.path, reason);
        }
        let Some(target_cond) = &target.cond else {
            return;
        };
        let around = at.scope.iter().filter_map(|level| level.cond);
        let mut known = around.chain(&at.field.cond);
        if !known.any(|cond| cond.implies(target_cond)) {
            let reason = format!("`{name}` can be absent: repeat its condition `{target_cond}`");
            self.invalid(MESSAGE, at.key, at.path, reason);
        }
    }

    /// `when` values must be values of the enum of the first field.
    pub(super) fn when_values(&mut self, key: &str, when: &Cond, first: Option<&TcpField>) {
        let Some((first, e)) = first.and_then(|f| Some((f, self.enum_of(f)?))) else {
            return;
        };
        for c in when.comparisons() {
            let is_value = matches!(c.op, CmpOp::Eq | CmpOp::Ne);
            if is_value && !e.wire_values().iter().any(|v| v.value == c.value) {
                let reason = format!(
                    "`when` compares with {}, which is not a value of `{}`",
                    c.value, e.name
                );
                self.invalid(MESSAGE, key, &first.name, reason);
            }
        }
    }
}

/// Whether a type has a certain key.
#[derive(Clone, Copy)]
enum Need {
    Yes,
    Optional,
    No,
}
