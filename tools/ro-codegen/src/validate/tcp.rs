//! Checks of TCP opcodes and messages. The fields are checked in `tcp_field`.

use super::{
    Checker, FieldView, PHASE_1, Quantity, TyState, ValidationError, duplicates, is_placeholder,
};
use crate::kind::{message_key, opcode_key};
use crate::model::{Cond, FieldConst, IntTy, TcpField, TcpMessage, TcpOpcode, TcpTy};

pub(super) const MESSAGE: &str = "tcp_message";

impl<'c> Checker<'c> {
    pub(super) fn tcp(&mut self) {
        let opcodes = &self.catalog.tcp;
        let names = opcodes.iter().map(|o| {
            let key = opcode_key(i64::from(o.id));
            (o.name.clone(), self.places("tcp_opcode", &key))
        });
        let found = duplicates("tcp_opcode_name", names);
        self.findings.extend(found);
        for opcode in opcodes {
            let key = opcode_key(i64::from(opcode.id));
            let phase_1 = opcode.phase == PHASE_1;
            self.record("tcp_opcode", &key, &opcode.meta, phase_1, &[]);
            self.record_name("tcp_opcode", &key, &opcode.name);
            let places = self.places("tcp_opcode", &key);
            let names = opcode.sub_opcodes.iter();
            let names = names.map(|m| (format!("{key} {}", m.name), places.clone()));
            self.findings.extend(duplicates("tcp_message_name", names));
            for (i, message) in opcode.sub_opcodes.iter().enumerate() {
                let own = message_key(
                    message.sub_id.map(i64::from),
                    message.direction.as_str(),
                    message.when.as_ref(),
                );
                let key = format!("{key}/{own}");
                self.message(opcode, message, &key);
                self.overlaps(&opcode.sub_opcodes[..i], message, &key);
            }
        }
    }

    fn record_name(&mut self, kind: &'static str, key: &str, name: &str) {
        if is_placeholder(name) {
            self.findings.push(ValidationError::ForbiddenName {
                kind,
                key: key.to_owned(),
                field: String::new(),
            });
        }
    }

    fn message(&mut self, opcode: &TcpOpcode, message: &'c TcpMessage, key: &str) {
        let mut fields = Vec::new();
        views(&message.fields, "", "", &mut fields);
        let phase_1 = message.phase.or(opcode.phase) == PHASE_1;
        self.record(MESSAGE, key, &message.meta, phase_1, &fields);
        self.record_name(MESSAGE, key, &message.name);
        self.selection(opcode, message, key);
        self.tcp_fields(key, &message.fields);
    }

    /// A decoder must be able to choose the layout from the opcode, the sub-opcode and `when`.
    fn selection(&mut self, opcode: &TcpOpcode, message: &TcpMessage, key: &str) {
        let same_direction = || {
            let all = opcode.sub_opcodes.iter();
            all.filter(|m| m.direction == message.direction)
        };
        if message.sub_id.is_some_and(|id| id > 0xff) {
            self.invalid(MESSAGE, key, "", "`sub_id` is one byte on the wire");
        }
        if message.sub_id.is_none() && same_direction().any(|m| m.sub_id.is_some()) {
            let reason = "has no `sub_id`, but another message of this direction has one";
            self.invalid(MESSAGE, key, "", reason);
        }
        let Some(when) = &message.when else {
            if same_direction().any(|m| m.sub_id == message.sub_id && m.when.is_some()) {
                let reason = "needs `when`: another message has the same sub_id and direction";
                self.invalid(MESSAGE, key, "", reason);
            }
            return;
        };
        self.when_values(key, when, message.fields.first());
        let is_byte = |f: &&TcpField| matches!(f.ty, TcpTy::Int(IntTy::U8) | TcpTy::Bool8);
        let first = message.fields.first().filter(is_byte);
        let mut comparisons = when.comparisons();
        let reason = if !comparisons.all(|c| first.is_some_and(|f| f.name == c.field)) {
            "`when` may only test the first field, which must be a single byte"
        } else if byte_values(when).next().is_none() {
            "`when` is never true"
        } else if let Some(FieldConst::Int(v)) = first.and_then(|f| f.constant.as_ref())
            && !when.holds_for(*v)
        {
            "`when` contradicts the `const` of the first field"
        } else {
            return;
        };
        self.invalid(MESSAGE, key, "", reason);
    }

    /// No value of the first byte may select two layouts.
    fn overlaps(&mut self, earlier: &[TcpMessage], message: &TcpMessage, key: &str) {
        let Some(when) = &message.when else { return };
        for other in earlier {
            let same = (other.sub_id, other.direction) == (message.sub_id, message.direction);
            let Some(other_when) = other.when.as_ref().filter(|_| same) else {
                continue;
            };
            if let Some(v) = byte_values(when).find(|v| other_when.holds_for(*v)) {
                let reason = format!("`when` overlaps with `{}`: both match {v}", other.name);
                self.invalid(MESSAGE, key, "", reason);
            }
        }
    }
}

/// The values of a byte for which the condition holds.
fn byte_values(when: &Cond) -> impl Iterator<Item = i64> {
    (0..=i64::from(u8::MAX)).filter(|v| when.holds_for(*v))
}

/// Path of a field in findings.
pub(super) fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}.{name}")
    }
}

/// The fields and all their members, each field before its members.
fn views<'f>(
    fields: &'f [TcpField],
    parent: &str,
    parent_place: &str,
    out: &mut Vec<FieldView<'f>>,
) {
    // A field the build does not have is no open point of the build.
    for f in fields.iter().filter(|f| !f.absent) {
        let path = join(parent, &f.name);
        let place = format!("{parent_place}fields/{}", f.name);
        let members_place = format!("{place}/");
        out.push(FieldView {
            path: path.clone(),
            place,
            name: &f.name,
            meaning: &f.meaning,
            status: f.status,
            ty: match &f.ty {
                TcpTy::Unresolved(_) => TyState::Unresolved(f.ty.to_string()),
                TcpTy::Unknown(ty) => TyState::Unknown(ty.clone()),
                _ => TyState::Known,
            },
            // An enum names the values and a constant fixes the value: neither needs a unit.
            quantity: (matches!(f.ty, TcpTy::Int(_) | TcpTy::F32 | TcpTy::F64)
                && f.enum_name.is_none()
                && f.constant.is_none())
            .then(|| Quantity::of(f.unit.as_deref(), f.range.as_deref())),
        });
        views(&f.fields, &path, &members_place, out);
    }
}
