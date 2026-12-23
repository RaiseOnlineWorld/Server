//! Matrix fields to catalog fields: names, types, lengths, conditions, constants, enums and texts.

use std::collections::{BTreeSet, HashMap};

use super::fixes::{EncodingFix, FIXES_NAME, FieldFix, Rewrite, TcpFixes};
use super::matrix::MatrixField;
use crate::ident;
use crate::legacy::LegacyError;
use crate::legacy::text::{
    guard_hits, join_sentences, sanitize_evidence, scrub_observations, scrub_value_source,
};
use crate::model::{
    Cond, ConstPolicy, Encoding, EnumDef, FieldConst, IntTy, LenSpec, TcpField, TcpTy,
};

/// Hungarian prefixes of SDK member names (R-RUST-5: not carried over), longest first. They are
/// removed only when an upper-case letter follows: `mSMaxWeight` → `MaxWeight`, `iTotalAtackPower`
/// → `TotalAtackPower`, but `isSuccess` stays.
const HUNGARIAN: [&str; 6] = ["mBy", "mS", "mB", "m", "i", "b"];

/// Lookups into the fix tables and the enums, and which fixes were used.
pub(super) struct Converter<'a> {
    field_fixes: HashMap<(&'a str, &'a str), &'a FieldFix>,
    encodings: HashMap<(&'a str, &'a str), &'a EncodingFix>,
    rewrites: HashMap<(&'a str, &'a str, &'a str), &'a Rewrite>,
    renames: HashMap<&'a str, &'a str>,
    /// Enum name (catalog or unambiguous client name) → (catalog name, wire values).
    enums: HashMap<String, (String, Vec<i64>)>,
    /// `kind layout path` of every fix that was applied.
    pub used: BTreeSet<String>,
}

/// The enclosing field lists: matrix name → catalog name, innermost last.
pub(super) type Scopes = Vec<HashMap<String, String>>;

impl<'a> Converter<'a> {
    pub fn new(fixes: &'a TcpFixes, enums: &[EnumDef]) -> Self {
        let mut by_client: HashMap<&str, Vec<&EnumDef>> = HashMap::new();
        for e in enums {
            by_client
                .entry(e.client_name.as_deref().unwrap_or(&e.name))
                .or_default()
                .push(e);
        }
        let mut index = HashMap::new();
        for e in enums {
            let values = e.wire_values().iter().map(|v| v.value).collect::<Vec<_>>();
            index.insert(e.name.clone(), (e.name.clone(), values.clone()));
            if let Some(client) = &e.client_name {
                // A client name shared by two enums names neither.
                if by_client.get(client.as_str()).is_some_and(|v| v.len() == 1) {
                    index.insert(client.clone(), (e.name.clone(), values));
                }
            }
        }
        Self {
            field_fixes: fixes
                .field
                .iter()
                .map(|f| ((f.layout.as_str(), f.path.as_str()), f))
                .collect(),
            encodings: fixes
                .encoding
                .iter()
                .map(|f| ((f.layout.as_str(), f.path.as_str()), f))
                .collect(),
            rewrites: fixes
                .rewrite
                .iter()
                .map(|f| ((f.layout.as_str(), f.path.as_str(), f.key.as_str()), f))
                .collect(),
            renames: fixes
                .rename
                .iter()
                .map(|r| (r.matrix.as_str(), r.name.as_str()))
                .collect(),
            enums: index,
            used: BTreeSet::new(),
        }
    }

    /// Fixes that were never applied, as warnings.
    pub fn unused(&self) -> Vec<String> {
        let mut out = Vec::new();
        let all = self
            .field_fixes
            .keys()
            .map(|(l, p)| format!("field {l} {p}"))
            .chain(
                self.encodings
                    .keys()
                    .map(|(l, p)| format!("encoding {l} {p}")),
            )
            .chain(
                self.rewrites
                    .keys()
                    .map(|(l, p, k)| format!("rewrite {l} {p} {k}")),
            )
            .chain(self.renames.keys().map(|m| format!("rename {m}")));
        for key in all {
            if !self.used.contains(&key) {
                out.push(format!("{FIXES_NAME}: unused {key}"));
            }
        }
        out.sort();
        out
    }

    fn field_fix(&mut self, layout: &str, path: &str) -> Option<&'a FieldFix> {
        let fix = self.field_fixes.get(&(layout, path)).copied();
        if fix.is_some() {
            self.used.insert(format!("field {layout} {path}"));
        }
        fix
    }

    /// The closest fix with `recursive` on an enclosing field.
    fn inherited(&mut self, layout: &str, path: &str) -> Option<&'a FieldFix> {
        let mut prefix = path;
        while let Some((parent, _)) = prefix.rsplit_once('.') {
            if let Some(fix) = self.field_fixes.get(&(layout, parent)).copied()
                && fix.recursive
            {
                return Some(fix);
            }
            prefix = parent;
        }
        None
    }

    /// The hand-written replacement of a text, if the table has one. It is taken as it is (not
    /// scrubbed) and still passes the guard.
    fn rewrite(&mut self, layout: &str, path: &str, key: &str) -> Option<String> {
        let r = self.rewrites.get(&(layout, path, key))?;
        self.used.insert(format!("rewrite {layout} {path} {key}"));
        Some(r.text.clone())
    }

    /// Catalog name and client name of a matrix field.
    fn name(
        &mut self,
        layout: &str,
        path: &str,
        matrix: &str,
    ) -> Result<(String, Option<String>), LegacyError> {
        if let Some(name) = self
            .field_fixes
            .get(&(layout, path))
            .and_then(|f| f.name.clone())
        {
            return Ok((name, Some(matrix.to_owned())));
        }
        if let Some(name) = self.renames.get(matrix).copied() {
            self.used.insert(format!("rename {matrix}"));
            return Ok((name.to_owned(), Some(matrix.to_owned())));
        }
        let stripped = strip_hungarian(matrix);
        let name = ident::snake(stripped)
            .map_err(|e| convert(layout, path, &format!("name `{matrix}` {e}")))?;
        let client = (stripped != matrix).then(|| matrix.to_owned());
        Ok((name, client))
    }

    /// Converts one field list; `parent` is the matrix path of the enclosing field.
    pub fn list(
        &mut self,
        layout: &str,
        parent: &str,
        fields: &[MatrixField],
        scopes: &mut Scopes,
    ) -> Result<Vec<TcpField>, LegacyError> {
        let mut names = HashMap::new();
        let mut seen = BTreeSet::new();
        for f in fields {
            let (name, _) = self.name(layout, &join(parent, &f.name), &f.name)?;
            if !seen.insert(name.clone()) {
                return Err(convert(
                    layout,
                    &join(parent, &f.name),
                    &format!(
                        "catalog name `{name}` is used twice in the list; rename one in {FIXES_NAME}"
                    ),
                ));
            }
            names.insert(f.name.clone(), name);
        }
        scopes.push(names);
        let mut out = Vec::with_capacity(fields.len());
        for (i, f) in fields.iter().enumerate() {
            let previous = i.checked_sub(1).and_then(|p| out.get(p)).cloned();
            out.push(self.field(layout, parent, f, previous.as_ref(), scopes)?);
        }
        scopes.pop();
        Ok(out)
    }

    fn field(
        &mut self,
        layout: &str,
        parent: &str,
        f: &MatrixField,
        previous: Option<&TcpField>,
        scopes: &mut Scopes,
    ) -> Result<TcpField, LegacyError> {
        let path = join(parent, &f.name);
        let fix = self.field_fix(layout, &path);
        let inherited = self.inherited(layout, &path);
        let (name, client_name) = self.name(layout, &path, &f.name)?;
        let error = |m: &str| convert(layout, &path, m);

        let mut out = TcpField {
            absent: false,
            name,
            client_name,
            ty: TcpTy::Bytes,
            enum_name: None,
            len: None,
            inflated_len: None,
            encoding: None,
            constant: None,
            const_policy: None,
            cond: None,
            meaning: String::new(),
            secret: fix.is_some_and(|f| f.secret),
            sensitive: fix.is_some_and(|f| f.sensitive),
            unit: None,
            range: fix.and_then(|f| f.range.clone()),
            value_source: None,
            status: fix
                .and_then(|f| f.status)
                .or(inherited.and_then(|f| f.status)),
            note: None,
            fields: Vec::new(),
        };
        let mut notes: Vec<String> = Vec::new();
        if let Some(note) = fix
            .and_then(|f| f.note.clone())
            .or(inherited.and_then(|f| f.note.clone()))
        {
            notes.push(note);
        }

        let (kind, inner) = match f.ty.split_once('<') {
            Some((kind, rest)) => (kind, rest.strip_suffix('>')),
            None => (f.ty.as_str(), None),
        };
        match (kind, inner) {
            ("shortstring", None) => {
                let enc = self
                    .encodings
                    .get(&(layout, path.as_str()))
                    .copied()
                    .ok_or_else(|| error(&format!("string without encoding in {FIXES_NAME}")))?;
                self.used.insert(format!("encoding {layout} {path}"));
                out.len = Some(LenSpec::Prefix(IntTy::U16));
                match enc.encoding.as_str() {
                    "utf8" => (out.ty, out.encoding) = (TcpTy::String, Some(Encoding::Utf8)),
                    "ansi" => (out.ty, out.encoding) = (TcpTy::String, Some(Encoding::Ansi)),
                    "bytes" => out.ty = TcpTy::Bytes,
                    other => return Err(error(&format!("unknown encoding `{other}`"))),
                }
                notes.push(format!("Encoding: {}", enc.evidence));
            }
            ("fstring", None) => out.ty = TcpTy::FString,
            ("bytes", None) => {
                out.len = Some(match (&f.length_from, f.size) {
                    (Some(from), _) => LenSpec::Field(
                        resolve(scopes, from)
                            .ok_or_else(|| error(&format!("length field `{from}` not found")))?,
                    ),
                    (None, Some(n)) if n > 0 => LenSpec::Fixed(n),
                    _ => return Err(error("bytes without size or length field")),
                });
            }
            ("struct", Some(inner)) => {
                out.ty = TcpTy::Struct(inner.to_owned());
                out.fields = self.list(
                    layout,
                    &path,
                    f.elements.as_deref().unwrap_or_default(),
                    scopes,
                )?;
            }
            ("array", Some(inner)) => {
                out.ty = TcpTy::Array(inner.to_owned());
                let count = f
                    .count
                    .as_deref()
                    .ok_or_else(|| error("array without count"))?;
                out.len =
                    Some(LenSpec::Field(resolve(scopes, count).ok_or_else(|| {
                        error(&format!("count field `{count}` not found"))
                    })?));
                out.fields = self.list(
                    layout,
                    &path,
                    f.elements.as_deref().unwrap_or_default(),
                    scopes,
                )?;
            }
            ("zlib", Some("message")) => {
                out.ty = TcpTy::ZlibMessage;
                out.len = Some(LenSpec::Rest);
                let length = previous
                    .filter(|p| matches!(p.ty, TcpTy::Int(_)))
                    .ok_or_else(|| {
                        error("zlib message without an integer length field in front")
                    })?;
                out.inflated_len = Some(length.name.clone());
            }
            (simple, None) => {
                out.ty = TcpTy::from(simple.to_owned());
                if matches!(
                    out.ty,
                    TcpTy::Unknown(_) | TcpTy::Unresolved(_) | TcpTy::Struct(_) | TcpTy::Array(_)
                ) {
                    return Err(error(&format!("unknown matrix type `{}`", f.ty)));
                }
            }
            _ => return Err(error(&format!("unknown matrix type `{}`", f.ty))),
        }

        if let Some(present_if) = &f.present_if {
            let text = rename_identifiers(present_if, scopes).map_err(|m| error(&m))?;
            out.cond = Some(Cond::parse(&text).map_err(|e| error(&e.to_string()))?);
        }
        if let Some((constant, policy)) =
            constant(f, &out.ty, out.len.as_ref()).map_err(|m| error(&m))?
        {
            out.constant = Some(constant);
            out.const_policy = policy;
        }
        if let Some(policy) = fix.and_then(|f| f.const_policy) {
            if out.constant.is_none() {
                return Err(error("const_policy for a field without constant"));
            }
            out.const_policy = Some(policy);
        }
        if let TcpTy::Int(int) = out.ty
            && out.constant.is_none()
            && !fix.is_some_and(|f| f.no_enum)
        {
            out.enum_name = self.enum_for(&f.semantic, int);
        }

        let semantic = self
            .rewrite(layout, &path, "semantic")
            .unwrap_or_else(|| scrub_observations(&f.semantic));
        out.meaning = fix.and_then(|f| f.meaning.clone()).unwrap_or(semantic);
        let value_source = self
            .rewrite(layout, &path, "valueSource")
            .unwrap_or_else(|| scrub_value_source(&f.value_source));
        if !value_source.trim().is_empty() && value_source != out.meaning {
            out.value_source = Some(value_source);
        }
        if let Some(evidence) = sanitize_evidence(&f.evidence) {
            notes.push(format!("Evidence (captured values removed): {evidence}"));
        }
        if !notes.is_empty() {
            out.note = Some(join_sentences(notes.iter().map(String::as_str)));
        }
        for text in [
            Some(&out.meaning),
            out.value_source.as_ref(),
            out.note.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            let hits = guard_hits(text);
            if !hits.is_empty() {
                return Err(error(&format!(
                    "text matches the secret guard ({})",
                    hits.join(", ")
                )));
            }
        }
        Ok(out)
    }

    /// The enum the semantic names, when it names exactly one and all its values fit `int`.
    fn enum_for(&self, semantic: &str, int: IntTy) -> Option<String> {
        let mut found: BTreeSet<&str> = BTreeSet::new();
        for word in semantic.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if let Some((name, _)) = self.enums.get(word) {
                found.insert(name);
            }
        }
        let mut found = found.into_iter();
        let (Some(name), None) = (found.next(), found.next()) else {
            return None;
        };
        let (_, values) = self.enums.get(name)?;
        values
            .iter()
            .all(|v| int.contains(*v))
            .then(|| name.to_owned())
    }
}

pub(super) fn convert(layout: &str, path: &str, message: &str) -> LegacyError {
    LegacyError::Convert(format!("{layout} {path}: {message}"))
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}.{name}")
    }
}

pub(super) fn strip_hungarian(name: &str) -> &str {
    for prefix in HUNGARIAN {
        if let Some(rest) = name.strip_prefix(prefix)
            && rest.starts_with(|c: char| c.is_ascii_uppercase())
        {
            return rest;
        }
    }
    name
}

/// The catalog name of a matrix name, innermost scope first.
fn resolve(scopes: &Scopes, matrix: &str) -> Option<String> {
    scopes.iter().rev().find_map(|s| s.get(matrix).cloned())
}

/// Replaces every field name of a matrix condition with its catalog name.
fn rename_identifiers(text: &str, scopes: &Scopes) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| -> Result<(), String> {
        if word.is_empty() {
            return Ok(());
        }
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(word);
        } else {
            let name = resolve(scopes, word)
                .ok_or_else(|| format!("condition names unknown field `{word}`"))?;
            out.push_str(&name);
        }
        word.clear();
        Ok(())
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out)?;
            out.push(c);
        }
    }
    flush(&mut word, &mut out)?;
    Ok(out)
}

/// The constant the matrix gives in `valueSource` (`constant 0x02`, `constant bytes a1 68`,
/// `constant zero bytes`, `empty string literal …`), and the decoder policy: bytes the receiver
/// never reads (alignment holes, skipped bytes) are preserved, everything else is rejected.
fn constant(
    f: &MatrixField,
    ty: &TcpTy,
    len: Option<&LenSpec>,
) -> Result<Option<(FieldConst, Option<ConstPolicy>)>, String> {
    let text = f.value_source.trim();
    let lower = format!("{} {}", f.semantic, f.value_source).to_ascii_lowercase();
    let unread = ["never read", "skipped", "steps over"]
        .iter()
        .any(|w| lower.contains(w));
    if text.starts_with("empty string literal") {
        return Ok(matches!(ty, TcpTy::String).then_some((FieldConst::Hex(Vec::new()), None)));
    }
    let Some(rest) = text.strip_prefix("constant") else {
        return Ok(None);
    };
    let rest = rest.trim_start();
    let constant = match (ty, len) {
        (TcpTy::Int(_) | TcpTy::Bool8, _) => {
            let token = rest.split_whitespace().next().unwrap_or_default();
            let value = match token.strip_prefix("0x") {
                Some(hex) => i64::from_str_radix(hex, 16),
                None => token.parse(),
            }
            .map_err(|_| format!("constant `{text}` is not a number"))?;
            FieldConst::Int(value)
        }
        (TcpTy::Bytes, Some(LenSpec::Fixed(n))) => {
            let size = usize::try_from(*n).map_err(|e| e.to_string())?;
            let rest = rest.strip_prefix("bytes").unwrap_or(rest).trim_start();
            let bytes = if rest.starts_with("zero") {
                vec![0; size]
            } else {
                let mut bytes = Vec::new();
                for token in rest.split_whitespace() {
                    let digits = token.strip_prefix("0x").unwrap_or(token);
                    match u8::from_str_radix(digits, 16) {
                        Ok(b) if digits.len() == 2 => bytes.push(b),
                        _ => break,
                    }
                }
                bytes
            };
            if bytes.len() != size {
                return Err(format!("constant `{text}` does not have {size} bytes"));
            }
            FieldConst::Hex(bytes)
        }
        _ => return Err(format!("constant `{text}` for a field of type {ty}")),
    };
    let policy = (unread || matches!(ty, TcpTy::Bytes)).then_some(ConstPolicy::Preserve);
    Ok(Some((constant, policy)))
}

#[cfg(test)]
mod tests {
    use super::strip_hungarian;

    #[test]
    fn hungarian_prefixes_are_removed_before_an_upper_case_letter() {
        assert_eq!(strip_hungarian("mSMaxWeight"), "MaxWeight");
        assert_eq!(strip_hungarian("mByAPBonusAmount"), "APBonusAmount");
        assert_eq!(strip_hungarian("mBStrStats"), "StrStats");
        assert_eq!(strip_hungarian("mTotalGearScore"), "TotalGearScore");
        assert_eq!(strip_hungarian("iTotalAtackPower"), "TotalAtackPower");
        assert_eq!(strip_hungarian("isSuccess"), "isSuccess");
        assert_eq!(strip_hungarian("bagsList"), "bagsList");
        assert_eq!(strip_hungarian("mountId"), "mountId");
    }
}
