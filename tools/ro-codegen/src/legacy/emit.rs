//! Writes catalog records as TOML in the layout of the hand-written catalog files: one table per
//! record, keys in model order, enum values one per line, nested TCP fields as nested tables.

use std::fmt::Write;

use crate::model::{
    ConstPolicy, ConstValue, Constant, EnumDef, EnumValue, FieldConst, LenSpec, Meta, NmtMessage,
    NmtParam, RepField, Rpc, RpcParam, StructDef, TcpField, TcpMessage, TcpOpcode, UdpClass,
};

use super::rpc::RpcLayer;
use super::udp::ClassLayer;

/// A TOML basic string.
pub(super) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Accumulates `key = value` lines.
struct Lines(String);

impl Lines {
    fn line(&mut self, text: &str) {
        self.0.push_str(text);
        self.0.push('\n');
    }

    fn str(&mut self, key: &str, value: &str) {
        self.line(&format!("{key} = {}", quote(value)));
    }

    fn opt_str(&mut self, key: &str, value: Option<&str>) {
        if let Some(value) = value {
            self.str(key, value);
        }
    }

    fn raw(&mut self, key: &str, value: impl std::fmt::Display) {
        self.line(&format!("{key} = {value}"));
    }

    fn meta(&mut self, meta: &Meta) {
        self.str("source", &meta.source);
        self.str("status", meta.status.as_str());
        self.opt_str("decision", meta.decision.as_deref());
        self.opt_str("decision_reason", meta.decision_reason.as_deref());
    }
}

fn enum_value(v: &EnumValue) -> String {
    let client = v
        .client_name
        .as_deref()
        .map(|c| format!(", client_name = {}", quote(c)))
        .unwrap_or_default();
    format!(
        "    {{ name = {}{client}, value = {} }},",
        quote(&v.name),
        v.value
    )
}

/// One enum file.
pub(super) fn enum_file(header: &str, enums: &[EnumDef]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for e in enums {
        out.line("");
        out.line("[[enum]]");
        out.str("name", &e.name);
        out.opt_str("client_name", e.client_name.as_deref());
        if let Some(underlying) = e.underlying {
            out.str("underlying", underlying.as_str());
        }
        out.meta(&e.meta);
        out.line("values = [");
        for v in &e.values {
            out.line(&enum_value(v));
        }
        out.line("]");
    }
    out.0
}

fn comment(out: &mut Lines, header: &str) {
    for line in header.lines() {
        out.line(format!("# {line}").trim_end());
    }
}

/// One opcode file.
pub(super) fn opcode_file(header: &str, opcodes: &[TcpOpcode]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for o in opcodes {
        out.line("");
        out.line("[[opcode]]");
        out.raw("id", format!("{:#04x}", o.id));
        out.str("name", &o.name);
        out.str("group", &o.group);
        if let Some(phase) = o.phase {
            out.raw("phase", phase);
        }
        out.meta(&o.meta);
        for m in &o.sub_opcodes {
            message(&mut out, m);
        }
    }
    out.0
}

fn message(out: &mut Lines, m: &TcpMessage) {
    out.line("");
    out.line("[[opcode.sub_opcodes]]");
    if let Some(sub) = m.sub_id {
        out.raw("sub_id", format!("{sub:#04x}"));
    }
    out.str("direction", m.direction.as_str());
    if let Some(when) = &m.when {
        out.str("when", &when.to_string());
    }
    out.str("name", &m.name);
    if let Some(phase) = m.phase {
        out.raw("phase", phase);
    }
    if let Some(state) = m.impl_state {
        out.str("impl", state.as_str());
    }
    out.meta(&m.meta);
    fields(out, "opcode.sub_opcodes.fields", &m.fields);
}

fn len(spec: &LenSpec) -> String {
    match spec {
        LenSpec::Fixed(n) => format!("{{ fixed = {n} }}"),
        LenSpec::Field(f) => format!("{{ field = {} }}", quote(f)),
        LenSpec::Prefix(int) => format!("{{ prefix = {} }}", quote(int.as_str())),
        LenSpec::Rest => quote("rest"),
    }
}

fn constant(c: &FieldConst) -> String {
    match c {
        FieldConst::Int(v) if *v >= 0 => format!("{{ int = {v:#x} }}"),
        FieldConst::Int(v) => format!("{{ int = {v} }}"),
        FieldConst::Hex(bytes) => {
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{{ hex = {} }}", quote(&hex))
        }
    }
}

fn fields(out: &mut Lines, table: &str, list: &[TcpField]) {
    for f in list {
        out.line("");
        out.line(&format!("[[{table}]]"));
        out.str("name", &f.name);
        out.opt_str("client_name", f.client_name.as_deref());
        out.str("type", &f.ty.to_string());
        out.opt_str("enum", f.enum_name.as_deref());
        if let Some(spec) = &f.len {
            out.raw("len", len(spec));
        }
        out.opt_str("inflated_len", f.inflated_len.as_deref());
        if let Some(encoding) = f.encoding {
            let text = match encoding {
                crate::model::Encoding::Utf8 => "utf8",
                crate::model::Encoding::Ansi => "ansi",
                crate::model::Encoding::Unresolved => "unresolved",
            };
            out.str("encoding", text);
        }
        if let Some(c) = &f.constant {
            out.raw("const", constant(c));
        }
        match f.const_policy {
            Some(ConstPolicy::Preserve) => out.str("const_policy", "preserve"),
            Some(ConstPolicy::Reject) => out.str("const_policy", "reject"),
            None => {}
        }
        if let Some(cond) = &f.cond {
            out.str("cond", &cond.to_string());
        }
        out.str("meaning", &f.meaning);
        if f.secret {
            out.raw("secret", true);
        }
        if f.sensitive {
            out.raw("sensitive", true);
        }
        out.opt_str("unit", f.unit.as_deref());
        out.opt_str("range", f.range.as_deref());
        out.opt_str("value_source", f.value_source.as_deref());
        if let Some(status) = f.status {
            out.str("status", status.as_str());
        }
        out.opt_str("note", f.note.as_deref());
        if !f.fields.is_empty() {
            fields(out, &format!("{table}.fields"), &f.fields);
        }
    }
}

/// Replicated class files (base layer).
pub(super) fn class_file(header: &str, classes: &[UdpClass]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for c in classes {
        out.line("");
        out.line("[[class]]");
        out.str("name", &c.name);
        out.str("path", &c.path);
        if let Some(phase) = c.phase {
            out.raw("phase", phase);
        }
        out.meta(&c.meta);
        for f in &c.fields {
            rep_field(&mut out, f);
        }
    }
    out.0
}

fn rep_field(out: &mut Lines, f: &RepField) {
    out.line("");
    out.line("[[class.fields]]");
    out.str("name", &f.name);
    out.opt_str("client_name", f.client_name.as_deref());
    out.str("type", &f.ty.to_string());
    if let Some(bits) = f.bits {
        out.raw("bits", bits);
    }
    if let Some(serde_json::Value::String(cond)) = f.cond.and_then(|c| serde_json::to_value(c).ok())
    {
        out.str("cond", &cond);
    }
    out.str("meaning", &f.meaning);
    if f.secret {
        out.raw("secret", true);
    }
    if f.sensitive {
        out.raw("sensitive", true);
    }
    out.opt_str("unit", f.unit.as_deref());
    out.opt_str("range", f.range.as_deref());
    out.opt_str("value_source", f.value_source.as_deref());
    if let Some(status) = f.status {
        out.str("status", status.as_str());
    }
    out.opt_str("note", f.note.as_deref());
}

fn param(out: &mut Lines, table: &str, p: &RpcParam) {
    out.line("");
    out.line(&format!("[[{table}]]"));
    out.str("name", &p.name);
    out.opt_str("client_name", p.client_name.as_deref());
    out.str("type", &p.ty.to_string());
    if let Some(bits) = p.bits {
        out.raw("bits", bits);
    }
    out.str("meaning", &p.meaning);
    if p.secret {
        out.raw("secret", true);
    }
    if p.sensitive {
        out.raw("sensitive", true);
    }
    out.opt_str("unit", p.unit.as_deref());
    out.opt_str("range", p.range.as_deref());
    out.opt_str("value_source", p.value_source.as_deref());
    if let Some(status) = p.status {
        out.str("status", status.as_str());
    }
    out.opt_str("note", p.note.as_deref());
}

/// The struct file.
pub(super) fn struct_file(header: &str, structs: &[StructDef]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for s in structs {
        out.line("");
        out.line("[[struct]]");
        out.str("name", &s.name);
        out.meta(&s.meta);
        for f in &s.fields {
            param(&mut out, "struct.fields", f);
        }
    }
    out.0
}

/// The build layer of the classes.
pub(super) fn class_layer_file(header: &str, layers: &[ClassLayer]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for l in layers {
        out.line("");
        out.line("[[class]]");
        out.str("name", &l.name);
        if let Some(sum) = l.checksum {
            out.raw("checksum", format!("{sum:#010x}"));
        }
        out.raw("net_field_count", l.net_field_count);
        out.meta(&l.meta);
        if l.handles.is_empty() {
            continue;
        }
        out.line("fields = [");
        for (name, handle) in &l.handles {
            out.line(&format!(
                "    {{ name = {}, handle = {handle} }},",
                quote(name)
            ));
        }
        out.line("]");
    }
    out.0
}

/// RPC files (base layer).
pub(super) fn rpc_file(header: &str, rpcs: &[Rpc]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for r in rpcs {
        out.line("");
        out.line("[[rpc]]");
        out.str("class", &r.class);
        out.str("name", &r.name);
        out.opt_str("client_name", r.client_name.as_deref());
        out.str("direction", r.direction.as_str());
        if let Some(kind) = r.kind {
            let text = match kind {
                crate::model::RpcKind::Server => "server",
                crate::model::RpcKind::Client => "client",
                crate::model::RpcKind::Multicast => "multicast",
            };
            out.str("kind", text);
        }
        if let Some(reliable) = r.reliable {
            out.raw("reliable", reliable);
        }
        if r.implemented_in_node {
            out.raw("implemented_in_node", true);
        }
        if let Some(phase) = r.phase {
            out.raw("phase", phase);
        }
        if let Some(state) = r.impl_state {
            out.str("impl", state.as_str());
        }
        out.meta(&r.meta);
        for p in &r.params {
            param(&mut out, "rpc.params", p);
        }
    }
    out.0
}

/// The build layer of the RPCs.
pub(super) fn rpc_layer_file(header: &str, layers: &[RpcLayer]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for l in layers {
        out.line("");
        out.line("[[rpc]]");
        out.str("class", &l.class);
        out.str("name", &l.name);
        out.raw("index", l.index);
        out.meta(&l.meta);
    }
    out.0
}

/// The NMT file.
pub(super) fn nmt_file(header: &str, messages: &[NmtMessage]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for m in messages {
        out.line("");
        out.line("[[nmt]]");
        out.raw("id", m.id);
        out.str("name", &m.name);
        if let Some(dir) = m.direction {
            let text = match dir {
                crate::model::NmtDir::S2C => "s2c",
                crate::model::NmtDir::C2S => "c2s",
                crate::model::NmtDir::Both => "both",
            };
            out.str("direction", text);
        }
        if let Some(phase) = m.phase {
            out.raw("phase", phase);
        }
        if let Some(state) = m.impl_state {
            out.str("impl", state.as_str());
        }
        out.meta(&m.meta);
        for p in &m.params {
            nmt_param(&mut out, p);
        }
    }
    out.0
}

fn nmt_param(out: &mut Lines, p: &NmtParam) {
    out.line("");
    out.line("[[nmt.params]]");
    out.str("name", &p.name);
    out.opt_str("client_name", p.client_name.as_deref());
    out.str("type", &p.ty.to_string());
    out.str("meaning", &p.meaning);
    if p.secret {
        out.raw("secret", true);
    }
    if p.sensitive {
        out.raw("sensitive", true);
    }
    out.opt_str("unit", p.unit.as_deref());
    out.opt_str("range", p.range.as_deref());
    out.opt_str("value_source", p.value_source.as_deref());
    if let Some(status) = p.status {
        out.str("status", status.as_str());
    }
    out.opt_str("note", p.note.as_deref());
}

/// The constants file.
pub(super) fn constant_file(header: &str, constants: &[Constant]) -> String {
    let mut out = Lines(String::new());
    comment(&mut out, header);
    for k in constants {
        out.line("");
        out.line("[[constant]]");
        out.str("name", &k.name);
        let value = match &k.value {
            Some(ConstValue::Int(v)) => Some(format!("{{ int = {v} }}")),
            Some(ConstValue::Hex(v)) => Some(format!("{{ hex = {} }}", quote(&format!("{v:#x}")))),
            Some(ConstValue::Str(s)) => Some(format!("{{ str = {} }}", quote(s))),
            None => None,
        };
        if let Some(value) = value {
            out.raw("value", value);
        }
        out.meta(&k.meta);
    }
    out.0
}
