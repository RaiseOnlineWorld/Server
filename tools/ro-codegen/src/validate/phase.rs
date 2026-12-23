//! Structs and enums have no phase of their own: they belong to phase 1 when a record of phase 1 uses
//! them.

use std::collections::BTreeSet;

use super::PHASE_1;
use crate::model::{Catalog, RepTy, TcpField};

/// What the records of phase 1 use, directly or through structs.
pub(crate) struct Phase1Uses<'c> {
    pub structs: BTreeSet<&'c str>,
    pub enums: BTreeSet<&'c str>,
}

impl<'c> Phase1Uses<'c> {
    pub fn new(c: &'c Catalog) -> Self {
        let mut uses = Self {
            structs: BTreeSet::new(),
            enums: BTreeSet::new(),
        };
        for opcode in &c.tcp {
            for m in &opcode.sub_opcodes {
                if m.phase.or(opcode.phase) == PHASE_1 {
                    uses.tcp(&m.fields);
                }
            }
        }
        let packets = c.packets.iter().filter(|r| r.phase == PHASE_1);
        for f in packets.flat_map(|r| &r.fields) {
            uses.enums.extend(f.enum_name.as_deref());
        }
        let classes = c.udp_classes.iter().filter(|r| r.phase == PHASE_1);
        let rpcs = c.rpcs.iter().filter(|r| r.phase == PHASE_1);
        let fields = classes.flat_map(|r| r.fields.iter().map(|f| &f.ty));
        let params = rpcs.flat_map(|r| r.params.iter().map(|p| &p.ty));
        let mut open: Vec<&RepTy> = fields.chain(params).collect();
        while let Some(ty) = open.pop() {
            match ty.element() {
                RepTy::Enum(name) => {
                    uses.enums.insert(name);
                }
                RepTy::Struct(name) if uses.structs.insert(name) => {
                    let definitions = c.structs.iter().filter(|s| s.name == *name);
                    open.extend(definitions.flat_map(|s| s.fields.iter().map(|f| &f.ty)));
                }
                _ => {}
            }
        }
        uses
    }

    fn tcp(&mut self, fields: &'c [TcpField]) {
        for f in fields {
            self.enums.extend(f.enum_name.as_deref());
            self.tcp(&f.fields);
        }
    }
}
